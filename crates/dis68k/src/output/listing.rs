use crate::hunk::types::{Hunk, HunkFile, HunkType};
use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Mnemonic, Operand};
use crate::m68k::variants::CpuVariant;
use crate::symbols::exec_base::ExecBaseTracker;
use crate::symbols::labels::{LabelledHunk, Labels};
use crate::symbols::references::{operand_reference, HunkAddress};
use crate::symbols::resolver::SymbolResolver;

use super::formatter::{format_instruction_with_names, FormatOptions, OperandPart};
use super::layout::{lay_out, read_long, read_pointer, HunkLayout, Item, ItemKind};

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
/// Walks each hunk in order. Code hunks are disassembled instruction by
/// instruction. Data hunks are formatted as `dc.b`/`dc.l` directives.
/// Memory that is reserved but not stored is shown as `ds.b`.
///
/// Unless `options.symbols` is off, everything the program refers to gets a
/// label. `resolver` can supply names for locations without a symbol, and for
/// calls through ExecBase.
pub fn generate_listing(
    hunk_file: &HunkFile,
    options: &ListingOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> Vec<ListingLine> {
    let mut out = Writer {
        lines: Vec::new(),
        options,
    };
    out.push("; Amiga Hunk Executable Disassembly".to_string());
    out.push(format!("; Hunks: {}", hunk_file.hunks.len()));
    out.push(String::new());

    let (layouts, references) = lay_out(hunk_file, options.cpu, options.symbols);
    let resolver = resolver.filter(|_| options.symbols);
    let labels = options.symbols.then(|| {
        let hunks = hunk_file.hunks.iter().zip(&layouts);
        let labelled = hunks.map(|(hunk, layout)| LabelledHunk {
            hunk,
            line_starts: layout.items.iter().map(|item| item.offset).collect(),
            end: layout.end,
        });
        Labels::new(labelled.collect(), &references, resolver)
    });

    for (hunk, layout) in hunk_file.hunks.iter().zip(&layouts) {
        write_header(&mut out, hunk);
        write_hunk(&mut out, hunk, layout, labels.as_ref(), resolver);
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
    layout: &HunkLayout,
    labels: Option<&Labels<'_>>,
    resolver: Option<&dyn SymbolResolver>,
) {
    let at = |offset| HunkAddress {
        hunk: hunk.index,
        offset,
    };
    let mut a6 = ExecBaseTracker::new();

    for item in &layout.items {
        if let Some(labels) = labels {
            for name in labels.names_at(at(item.offset)) {
                out.push(format!("{name}:"));
            }
            for (name, position) in labels.symbols_inside(at(item.offset), item.len) {
                out.push(format!("{name} equ {position}"));
            }
        }

        // Other code can arrive here with a different A6
        if layout.targets.contains(&item.offset) {
            a6.reset();
        }
        match &item.kind {
            ItemKind::Instruction(inst) => {
                let call = resolver.filter(|_| a6.a6_is_exec()).and_then(|resolver| {
                    detect_lvo_comment(&inst.mnemonic, &inst.operands, resolver)
                });
                write_instruction(out, hunk, layout, labels, inst, call);
                a6.step(inst, layout.relocations.touch(inst));
                // An entry inside this instruction skips part of it
                let inside = item.offset + 1..item.offset + item.len;
                if layout.targets.range(inside).next().is_some() {
                    a6.reset();
                }
            }
            _ => {
                a6.reset();
                write_data(out, hunk, layout, labels, item);
            }
        }
    }

    // A label can also mark the end of a hunk, after its last line
    let has_line_at_end = layout.items.last().is_some_and(|i| i.offset == layout.end);
    if let (Some(labels), false) = (labels, has_line_at_end) {
        for name in labels.names_at(at(layout.end)) {
            out.push(format!("{name}:"));
        }
    }
}

fn write_instruction(
    out: &mut Writer<'_>,
    hunk: &Hunk,
    layout: &HunkLayout,
    labels: Option<&Labels<'_>>,
    inst: &Instruction,
    comment: Option<String>,
) {
    let names = |index, part: OperandPart| {
        let reference = operand_reference(inst, index, part, hunk.index, &layout.relocations)?;
        labels?.reference(&reference)
    };
    let opts = FormatOptions {
        uppercase: out.options.uppercase,
    };
    let formatted = format_instruction_with_names(inst, &opts, &names);
    let mut text = out.columns(
        inst.address,
        &formatted.hex_bytes,
        &formatted.mnemonic,
        &formatted.operands,
    );
    if let Some(comment) = comment {
        text.push_str(&format!("  ; {comment}"));
    }
    out.push(text);
}

/// Write a line that is not an instruction.
fn write_data(
    out: &mut Writer<'_>,
    hunk: &Hunk,
    layout: &HunkLayout,
    labels: Option<&Labels<'_>>,
    item: &Item,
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
            let pointer = read_pointer(&hunk.data, item.offset, &layout.relocations);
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
            let text = &bytes[..bytes.len() - zeros as usize];
            let mut parts = Vec::new();
            if !text.is_empty() {
                parts.push(format!("\"{}\"", String::from_utf8_lossy(text)));
            }
            parts.extend((0..zeros).map(|_| "0".to_string()));
            // Text is readable without its hex
            (String::new(), "dc.b", parts.join(","))
        }
        ItemKind::Reserved => (String::new(), "ds.b", item.len.to_string()),
        ItemKind::Word => (digits.clone(), "dc.w", format!("${digits}")),
        _ => (digits.clone(), "dc.b", format!("${digits}")),
    };
    let text = out.columns(item.offset, &hex, directive, &value);
    out.push(text);
}

/// Detect if an instruction is a JSR/JMP through (displacement,A6) and
/// resolve the displacement as an LVO name.
fn detect_lvo_comment(
    mnemonic: &Mnemonic,
    operands: &[Operand],
    resolver: &dyn SymbolResolver,
) -> Option<String> {
    if !matches!(mnemonic, Mnemonic::Jsr | Mnemonic::Jmp) {
        return None;
    }

    for op in operands {
        if let Operand::Ea(EffectiveAddress::AddressDisplacement(6, disp)) = op {
            return resolver.resolve_lvo(*disp);
        }
    }

    None
}

/// Collects the lines of a listing.
struct Writer<'a> {
    lines: Vec<ListingLine>,
    options: &'a ListingOptions,
}

impl Writer<'_> {
    fn push(&mut self, text: String) {
        let line_number = self.lines.len() as u32 + 1;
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
