//! Works out what to print for each part of a program.

use std::collections::BTreeMap;

use crate::analysis::flow::{trace, Flow};
use crate::analysis::strings::quote;
use crate::analysis::values::{find_notes, Note};
use crate::hunk::types::{Hunk, HunkFile};
use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Mnemonic, Operand};
use crate::symbols::hardware;
use crate::symbols::labels::{LabelledHunk, Labels};
use crate::symbols::references::{
    operand_reference, read_long, read_pointer, HunkAddress, Reference, Relocations,
};
use crate::symbols::resolver::SymbolResolver;

use super::formatter::{format_instruction_with_names, FormatOptions, OperandPart};
use super::layout::{lay_out, HunkLayout, Item, ItemKind};
use super::listing::ListingOptions;

/// A disassembled program.
#[derive(Debug, Clone)]
pub struct Disassembly<'a> {
    /// Every hunk, or those that `ListingOptions::ranges` selects.
    pub hunks: Vec<DisassembledHunk<'a>>,
    /// Entry points from `ListingOptions::entries` where no instruction can
    /// start, or that are inside an instruction found from another entry.
    pub failed_entries: Vec<HunkAddress>,
}

/// The selected part of a hunk.
#[derive(Debug, Clone)]
pub struct DisassembledHunk<'a> {
    pub hunk: &'a Hunk,
    pub rows: Vec<Row<'a>>,
    /// Labels for the location after the last byte of the hunk.
    pub end_labels: Vec<String>,
}

/// One instruction or data directive.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    /// Position in the hunk.
    pub offset: u32,
    /// Size in memory.
    pub size: u32,
    pub kind: RowKind,
    /// The part of the contents that the file stores.
    pub bytes: &'a [u8],
    /// Set if a function starts here.
    pub function: Option<Function>,
    pub labels: Vec<String>,
    /// Symbols inside this row, each with its position relative to a label.
    pub inner_symbols: Vec<(String, String)>,
    /// The instruction or directive, such as `move.l` or `dc.b`.
    pub mnemonic: String,
    pub operands: String,
    /// What the operands mean, such as the name of a library function.
    pub comments: Vec<String>,
    /// This looks like a call to a library, but it is not known which one, or
    /// the library has no known function there.
    pub unnamed_call: bool,
}

/// What a row holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Instruction,
    /// Numbers and pointers.
    Data,
    Text,
    /// One byte repeated.
    Fill,
    /// Memory that the file reserves without giving its contents.
    Reserved,
}

/// How a program reaches a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// The program starts here, or `ListingOptions::entries` says so.
    pub entry: bool,
    /// Something takes the address, so there may be callers that are not known.
    pub address_taken: bool,
    /// The instructions that call this function.
    pub callers: Vec<HunkAddress>,
}

/// Disassemble a parsed hunk file.
///
/// Whatever the program can execute becomes instructions, and the rest data.
/// Unless `options.symbols` is off, everything the program refers to gets a
/// label. `resolver` can supply names for locations without a symbol, and for
/// calls to system libraries.
pub fn disassemble<'a>(
    hunk_file: &'a HunkFile,
    options: &ListingOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> Disassembly<'a> {
    let relocations: Vec<_> = hunk_file.hunks.iter().map(Relocations::from_hunk).collect();
    let flow = trace(hunk_file, &relocations, options.cpu, &options.entries);
    let (layouts, references) = lay_out(hunk_file, &relocations, &flow, options.symbols);
    let names = options.symbols.then(|| {
        let hunks = hunk_file.hunks.iter().zip(&layouts);
        let labelled = hunks.map(|(hunk, layout)| LabelledHunk {
            hunk,
            line_starts: layout.items.iter().map(|item| item.offset).collect(),
            end: layout.end,
        });
        Names {
            labels: Labels::new(labelled.collect(), &references, resolver),
            notes: find_notes(hunk_file, &relocations, &flow),
            flow: &flow,
            resolver,
        }
    });

    let hunks = hunk_file.hunks.iter().zip(&layouts);
    let failed = options.entries.iter().copied();
    Disassembly {
        hunks: hunks
            .filter_map(|(hunk, layout)| {
                let writer = HunkWriter {
                    hunk,
                    layout,
                    names: names.as_ref(),
                    options,
                };
                writer.write()
            })
            .collect(),
        failed_entries: failed
            .filter(|entry| !flow.instructions.contains_key(entry))
            .collect(),
    }
}

/// Turns the layout of one hunk into rows.
struct HunkWriter<'a, 'b> {
    hunk: &'a Hunk,
    layout: &'b HunkLayout<'b>,
    names: Option<&'b Names<'b>>,
    options: &'b ListingOptions,
}

impl<'a> HunkWriter<'a, '_> {
    /// `None` if no part of the hunk is selected.
    fn write(&self) -> Option<DisassembledHunk<'a>> {
        let ranges = &self.options.ranges;
        let index = self.hunk.index;
        if !ranges.is_empty() && !ranges.iter().any(|range| range.hunk == index) {
            return None;
        }
        let selected = |offset, len| {
            ranges.is_empty()
                || ranges
                    .iter()
                    .any(|range| range.overlaps(index, offset, len))
        };

        let items = self.layout.items.iter();
        let rows = items
            .filter(|item| selected(item.offset, item.len))
            .map(|item| self.row(item));
        let rows: Vec<_> = rows.collect();

        // A label can also mark the end of a hunk, after its last line
        let end = self.layout.end;
        let has_line_at_end = self.layout.items.last().is_some_and(|i| i.offset == end);
        let end_labels = match self.names {
            Some(names) if !has_line_at_end && selected(end, 0) => {
                names.labels.names_at(self.at(end))
            }
            _ => Vec::new(),
        };
        Some(DisassembledHunk {
            hunk: self.hunk,
            rows,
            end_labels,
        })
    }

    fn at(&self, offset: u32) -> HunkAddress {
        HunkAddress {
            hunk: self.hunk.index,
            offset,
        }
    }

    fn row(&self, item: &Item<'_>) -> Row<'a> {
        // Empty or cut short where the file does not store the contents
        let stored = self.hunk.data.len();
        let start = (item.offset as usize).min(stored);
        let end = (item.offset as usize + item.len as usize).min(stored);
        let mut row = Row {
            offset: item.offset,
            size: item.len,
            kind: RowKind::Data,
            bytes: &self.hunk.data[start..end],
            function: None,
            labels: Vec::new(),
            inner_symbols: Vec::new(),
            mnemonic: String::new(),
            operands: String::new(),
            comments: Vec::new(),
            unnamed_call: false,
        };
        if let Some(names) = self.names {
            let address = self.at(item.offset);
            row.function = function_at(address, names.flow);
            row.labels = names.labels.names_at(address);
            let inside = names.labels.symbols_inside(address, item.len);
            row.inner_symbols = inside
                .into_iter()
                .map(|(name, position)| (name.to_string(), position))
                .collect();
        }
        match &item.kind {
            ItemKind::Instruction(inst) => self.write_instruction(&mut row, inst),
            _ => self.write_data(&mut row, &item.kind),
        }
        row
    }

    fn write_instruction(&self, row: &mut Row<'_>, inst: &Instruction) {
        let operand_names = |index, part: OperandPart| {
            let relocations = self.layout.relocations;
            let reference = operand_reference(inst, index, part, self.hunk.index, relocations)?;
            self.names?.labels.reference(&reference)
        };
        let opts = FormatOptions {
            uppercase: self.options.uppercase,
        };
        let formatted = format_instruction_with_names(inst, &opts, &operand_names);
        row.kind = RowKind::Instruction;
        row.mnemonic = formatted.mnemonic;
        row.operands = formatted.operands;
        if let Some(names) = self.names {
            let (comments, named_call) = names.comments(self.at(inst.address));
            row.comments = comments;
            row.unnamed_call = !named_call && is_library_call(inst);
        }
    }

    /// Fill in a row that is not an instruction.
    fn write_data(&self, row: &mut Row<'_>, kind: &ItemKind<'_>) {
        let labels = self.names.map(|names| &names.labels);
        let digits = || -> String { row.bytes.iter().map(|b| format!("{b:02X}")).collect() };
        let (kind, directive, operands) = match *kind {
            ItemKind::Long => {
                let data = &self.hunk.data;
                let site = self.layout.relocations.get(row.offset);
                // Without symbols, pointers are plain numbers
                let pointer =
                    labels.and_then(|_| read_pointer(data, row.offset, self.layout.relocations));
                let name = pointer.and_then(|pointer| labels?.reference(&pointer));
                let value = match (name, pointer) {
                    // `*` is the address of this line
                    (Some(name), _) if site.is_some_and(|site| site.pc_relative) => {
                        format!("{name}-*")
                    }
                    (Some(name), _) => name,
                    (None, pointer) => {
                        // The parser has warned that this hunk does not exist
                        let missing = pointer.map(|pointer| format!("-> hunk_{}", pointer.hunk));
                        row.comments.extend(missing);
                        format!("${:08X}", read_long(data, row.offset))
                    }
                };
                (RowKind::Data, "dc.l", value)
            }
            ItemKind::Text { zeros } => {
                let text = &row.bytes[..row.bytes.len() - zeros as usize];
                let mut parts = quote(text);
                parts.extend((0..zeros).map(|_| "0".to_string()));
                (RowKind::Text, "dc.b", parts.join(","))
            }
            ItemKind::Offset(entry) => {
                let name = |at| labels?.reference(&Reference::local(at));
                let value = match (name(entry.target), name(entry.base)) {
                    (Some(target), Some(base)) => format!("{target}-{base}"),
                    _ => format!("${}", digits()),
                };
                (RowKind::Data, "dc.w", value)
            }
            ItemKind::Fill => {
                let value = format!("{},${:02X}", row.size, row.bytes[0]);
                (RowKind::Fill, "dcb.b", value)
            }
            ItemKind::Reserved => (RowKind::Reserved, "ds.b", row.size.to_string()),
            ItemKind::Word => (RowKind::Data, "dc.w", format!("${}", digits())),
            _ => (RowKind::Data, "dc.b", format!("${}", digits())),
        };
        row.kind = kind;
        row.mnemonic = directive.to_string();
        row.operands = operands;
    }
}

/// Everything known about a program that its bytes do not say.
struct Names<'a> {
    labels: Labels<'a>,
    notes: BTreeMap<HunkAddress, Vec<Note>>,
    flow: &'a Flow,
    resolver: Option<&'a dyn SymbolResolver>,
}

impl Names<'_> {
    /// What the operands of the instruction at an address mean, and whether
    /// that includes the name of a library function.
    fn comments(&self, at: HunkAddress) -> (Vec<String>, bool) {
        let mut named_call = false;
        let notes = self.notes.get(&at).into_iter().flatten();
        let comments = notes.filter_map(|note| match note {
            Note::Call { library, offset } => {
                let name = self.resolver?.resolve_lvo(library, *offset);
                named_call |= name.is_some();
                name
            }
            Note::Fixed(address) => hardware::register_name(*address),
            Note::Field { library, offset } => hardware::library_field(library, *offset),
        });
        (comments.collect(), named_call)
    }
}

/// Whether an instruction has the form of a library call: a jump to a vector
/// before the address in A6.
fn is_library_call(inst: &Instruction) -> bool {
    matches!(inst.mnemonic, Mnemonic::Jsr | Mnemonic::Jmp)
        && matches!(
            inst.operands[..],
            [Operand::Ea(EffectiveAddress::AddressDisplacement(6, offset))]
                if offset < 0 && offset % 6 == 0
        )
}

/// The function that starts at an address.
fn function_at(at: HunkAddress, flow: &Flow) -> Option<Function> {
    let callers = flow.functions.get(&at)?;
    let function = Function {
        entry: flow.entries.contains(&at),
        address_taken: flow.pointers.contains(&at),
        callers: callers.iter().copied().collect(),
    };
    // If nothing refers to this, it may not be a whole function
    let known = function.entry || function.address_taken || !function.callers.is_empty();
    known.then_some(function)
}
