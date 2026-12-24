use std::collections::BTreeMap;

use crate::analysis::flow::{trace, Flow};
use crate::analysis::strings::quote;
use crate::analysis::values::{find_notes, Note};
use crate::hunk::types::{Hunk, HunkFile, HunkType};
use crate::m68k::instruction::Instruction;
use crate::m68k::variants::CpuVariant;
use crate::symbols::hardware;
use crate::symbols::labels::{LabelledHunk, Labels};
use crate::symbols::references::{
    operand_reference, read_long, read_pointer, HunkAddress, Reference, Relocations,
};
use crate::symbols::resolver::SymbolResolver;

use super::formatter::{format_instruction_with_names, FormatOptions, OperandPart};
use super::layout::{lay_out, HunkLayout, Item, ItemKind};

/// How many callers of a function to print on one line.
const CALLERS_PER_LINE: usize = 8;

/// Options controlling the listing output.
#[derive(Debug, Clone)]
pub struct ListingOptions {
    pub show_hex: bool,
    pub show_addresses: bool,
    pub show_line_numbers: bool,
    pub uppercase: bool,
    pub cpu: CpuVariant,
    /// Enable symbol resolution (labels, relocations, LVO comments).
    pub symbols: bool,
}

impl Default for ListingOptions {
    fn default() -> Self {
        ListingOptions {
            show_hex: true,
            show_addresses: true,
            show_line_numbers: true,
            uppercase: false,
            cpu: CpuVariant::M68000,
            symbols: true,
        }
    }
}

/// A single line of the disassembly listing.
#[derive(Debug, Clone)]
pub struct ListingLine {
    pub line_number: u32,
    pub text: String,
}

/// Generate a complete disassembly listing from a parsed hunk file.
///
/// Walks each hunk in order. Whatever the program can execute is printed as
/// instructions, and the rest as `dc.b`, `dc.w` and `dc.l` directives. Memory
/// that is reserved but not stored is shown as `ds.b`.
///
/// Unless `options.symbols` is off, everything the program refers to gets a
/// label. `resolver` can supply names for locations without a symbol, and for
/// calls to system libraries.
pub fn generate_listing(
    hunk_file: &HunkFile,
    options: &ListingOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> Vec<ListingLine> {
    let mut out = Writer {
        lines: Vec::new(),
        after_blank: false,
        options,
    };
    out.push("; Amiga Hunk Executable Disassembly".to_string());
    out.push(format!("; Hunks: {}", hunk_file.hunks.len()));
    out.push(String::new());

    let relocations: Vec<_> = hunk_file.hunks.iter().map(Relocations::from_hunk).collect();
    let flow = trace(hunk_file, &relocations, options.cpu, &[]);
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

    for (hunk, layout) in hunk_file.hunks.iter().zip(&layouts) {
        write_header(&mut out, hunk);
        write_hunk(&mut out, hunk, layout, names.as_ref());
    }

    out.lines
}

fn write_header(out: &mut Writer<'_>, hunk: &Hunk) {
    let section_type = match hunk.hunk_type {
        HunkType::Code => "CODE",
        HunkType::Data => "DATA",
        HunkType::Bss => "BSS",
        _ => "UNKNOWN",
    };
    let default_name = format!("hunk_{}", hunk.index);
    let name = hunk.name.as_deref().unwrap_or(&default_name);
    out.push(String::new());
    out.push(format!(
        "; ──── SECTION {}, {} (hunk {}, {} bytes, mem={}) ────",
        name, section_type, hunk.index, hunk.alloc_size, hunk.memory_type
    ));

    if !hunk.symbols.is_empty() {
        out.push("; Symbols:".to_string());
        for sym in &hunk.symbols {
            out.push(format!(";   ${:08X}  {}", sym.value, sym.name));
        }
    }
    out.push(String::new());
}

fn write_hunk(
    out: &mut Writer<'_>,
    hunk: &Hunk,
    layout: &HunkLayout<'_>,
    names: Option<&Names<'_>>,
) {
    let at = |offset| HunkAddress {
        hunk: hunk.index,
        offset,
    };
    for item in &layout.items {
        let address = at(item.offset);
        if let Some(names) = names {
            write_function(out, address, names.flow);
            for name in names.labels.names_at(address) {
                out.push(format!("{name}:"));
            }
            for (name, position) in names.labels.symbols_inside(address, item.len) {
                out.push(format!("{name} equ {position}"));
            }
        }
        match &item.kind {
            ItemKind::Instruction(inst) => write_instruction(out, hunk, layout, names, inst),
            _ => write_data(out, hunk, layout, names.map(|names| &names.labels), item),
        }
    }

    // A label can also mark the end of a hunk, after its last line
    let has_line_at_end = layout.items.last().is_some_and(|i| i.offset == layout.end);
    if let (Some(names), false) = (names, has_line_at_end) {
        for name in names.labels.names_at(at(layout.end)) {
            out.push(format!("{name}:"));
        }
    }
}

fn write_instruction(
    out: &mut Writer<'_>,
    hunk: &Hunk,
    layout: &HunkLayout<'_>,
    names: Option<&Names<'_>>,
    inst: &Instruction,
) {
    let operand_names = |index, part: OperandPart| {
        let reference = operand_reference(inst, index, part, hunk.index, layout.relocations)?;
        names?.labels.reference(&reference)
    };
    let opts = FormatOptions {
        uppercase: out.options.uppercase,
    };
    let formatted = format_instruction_with_names(inst, &opts, &operand_names);
    let mut text = out.columns(
        inst.address,
        &formatted.hex_bytes,
        &formatted.mnemonic,
        &formatted.operands,
    );
    let address = HunkAddress {
        hunk: hunk.index,
        offset: inst.address,
    };
    let comments = names.map_or(Vec::new(), |names| names.comments(address));
    if !comments.is_empty() {
        text.push_str(&format!("  ; {}", comments.join(", ")));
    }
    out.push(text);
}

/// Write a line that is not an instruction.
fn write_data(
    out: &mut Writer<'_>,
    hunk: &Hunk,
    layout: &HunkLayout<'_>,
    labels: Option<&Labels<'_>>,
    item: &Item<'_>,
) {
    // Empty or cut short where the file does not store the contents
    let stored = hunk.data.len();
    let start = (item.offset as usize).min(stored);
    let end = (item.offset as usize + item.len as usize).min(stored);
    let bytes = &hunk.data[start..end];
    let digits: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();

    let (hex, directive, value) = match item.kind {
        ItemKind::Long => {
            let site = layout.relocations.get(item.offset);
            // Without symbols, pointers are plain numbers
            let pointer =
                labels.and_then(|_| read_pointer(&hunk.data, item.offset, layout.relocations));
            let number = format!("${:08X}", read_long(&hunk.data, item.offset));
            let value = match pointer {
                Some(pointer) => labels
                    .and_then(|labels| labels.reference(&pointer))
                    .map(|name| match site {
                        // `*` is the address of this line
                        Some(site) if site.pc_relative => format!("{name}-*"),
                        _ => name,
                    })
                    // The parser has warned that this hunk does not exist
                    .unwrap_or_else(|| format!("{number}  ; -> hunk_{}", pointer.hunk)),
                None => number,
            };
            (digits, "dc.l", value)
        }
        ItemKind::Text { zeros } => {
            let mut parts = quote(&bytes[..bytes.len() - zeros as usize]);
            parts.extend((0..zeros).map(|_| "0".to_string()));
            // Text is readable without its hex
            (String::new(), "dc.b", parts.join(","))
        }
        ItemKind::Offset(entry) => {
            let name = |at| labels?.reference(&Reference::local(at));
            let value = match (name(entry.target), name(entry.base)) {
                (Some(target), Some(base)) => format!("{target}-{base}"),
                _ => format!("${digits}"),
            };
            (digits, "dc.w", value)
        }
        ItemKind::Fill => {
            let value = format!("{},${:02X}", item.len, bytes[0]);
            (String::new(), "dcb.b", value)
        }
        ItemKind::Reserved => (String::new(), "ds.b", item.len.to_string()),
        ItemKind::Word => (digits.clone(), "dc.w", format!("${digits}")),
        _ => (digits.clone(), "dc.b", format!("${digits}")),
    };
    let text = out.columns(item.offset, &hex, directive, &value);
    out.push(text);
}

/// Everything known about a program that its bytes do not say.
struct Names<'a> {
    labels: Labels<'a>,
    notes: BTreeMap<HunkAddress, Vec<Note>>,
    flow: &'a Flow,
    resolver: Option<&'a dyn SymbolResolver>,
}

impl Names<'_> {
    /// What the operands of the instruction at an address mean.
    fn comments(&self, at: HunkAddress) -> Vec<String> {
        let notes = self.notes.get(&at).into_iter().flatten();
        notes
            .filter_map(|note| match note {
                Note::Call { library, offset } => self.resolver?.resolve_lvo(library, *offset),
                Note::Fixed(address) => hardware::register_name(*address),
                Note::Field { library, offset } => hardware::library_field(library, *offset),
            })
            .collect()
    }
}

/// Say that a function starts here, and what calls it.
fn write_function(out: &mut Writer<'_>, at: HunkAddress, flow: &Flow) {
    let Some(callers) = flow.functions.get(&at) else {
        return;
    };
    let callers: Vec<String> = callers
        .iter()
        .map(|caller| match caller.hunk {
            hunk if hunk == at.hunk => format!("{:08X}", caller.offset),
            hunk => format!("hunk {hunk} {:08X}", caller.offset),
        })
        .collect();
    let pointer = flow.pointers.contains(&at);
    let mut title = if flow.entries.contains(&at) {
        "; Program entry".to_string()
    } else if callers.is_empty() && !pointer {
        // Nothing refers to this, so it may not be a whole function
        return;
    } else {
        "; Function".to_string()
    };
    if pointer {
        title.push_str(", address taken");
    }
    let mut groups = callers.chunks(CALLERS_PER_LINE);
    if let Some(first) = groups.next() {
        title.push_str(&format!(", called from {}", first.join(", ")));
    }
    out.separate();
    out.push(title);
    for group in groups {
        out.push(format!(";   {}", group.join(", ")));
    }
}

/// Collects the lines of a listing.
struct Writer<'a> {
    lines: Vec<ListingLine>,
    /// Whether the last line is blank.
    after_blank: bool,
    options: &'a ListingOptions,
}

impl Writer<'_> {
    /// Leave a blank line, unless there is one.
    fn separate(&mut self) {
        if !self.after_blank {
            self.push(String::new());
        }
    }

    fn push(&mut self, text: String) {
        let line_number = self.lines.len() as u32 + 1;
        self.after_blank = text.is_empty();
        let text = if self.options.show_line_numbers {
            format!("{line_number:5}  {text}")
        } else {
            text
        };
        self.lines.push(ListingLine { line_number, text });
    }

    fn columns(&self, address: u32, hex: &str, mnemonic: &str, operands: &str) -> String {
        let mut parts = Vec::new();
        if self.options.show_addresses {
            parts.push(format!("{address:08X}"));
        }
        if self.options.show_hex {
            parts.push(format!("{hex:<20}"));
        }
        if operands.is_empty() {
            parts.push(format!("{mnemonic:<8}"));
        } else {
            parts.push(format!("{mnemonic:<8} {operands}"));
        }
        parts.join("  ")
    }
}
