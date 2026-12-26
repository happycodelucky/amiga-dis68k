use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::hunk::types::{Hunk, HunkFile, HunkType};
use crate::m68k::variants::CpuVariant;
use crate::symbols::references::HunkAddress;
use crate::symbols::resolver::SymbolResolver;
use crate::symbols::user::HunkRange;

use super::disassembly::{disassemble, DisassembledHunk, Disassembly, Function, Row, RowKind};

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
    /// Where to look for code besides the start of the program.
    pub entries: Vec<HunkAddress>,
    /// The parts of the program to print. All of it is analysed, and all of
    /// it is printed if this is empty.
    pub ranges: Vec<HunkRange>,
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
            entries: Vec::new(),
            ranges: Vec::new(),
        }
    }
}

/// A single line of the disassembly listing.
#[derive(Debug, Clone)]
pub struct ListingLine {
    pub line_number: u32,
    pub text: String,
}

/// Write control characters as escapes, such as `\u{1b}`.
///
/// Names in a file can hold anything. Printed as they are, some would send
/// commands to the user's terminal. Listings are already escaped, but names in
/// a [`HunkFile`] or a [`Disassembly`] are not.
pub fn escape_controls(text: &str) -> Cow<'_, str> {
    if !text.contains(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// Generate a disassembly listing from a parsed hunk file.
///
/// Walks each hunk in order. Whatever the program can execute is printed as
/// instructions, and the rest as `dc.b`, `dc.w` and `dc.l` directives. Memory
/// that is reserved but not stored is shown as `ds.b`.
///
/// This is [`disassemble`] followed by [`Disassembly::lines`].
pub fn generate_listing(
    hunk_file: &HunkFile,
    options: &ListingOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> Vec<ListingLine> {
    disassemble(hunk_file, options, resolver).lines(hunk_file, options)
}

impl Disassembly<'_> {
    /// Write the disassembly of `hunk_file` as text.
    pub fn lines(&self, hunk_file: &HunkFile, options: &ListingOptions) -> Vec<ListingLine> {
        let mut out = Writer {
            lines: Vec::new(),
            after_blank: false,
            options,
        };
        out.push(match hunk_file.unit.as_deref() {
            None => "; Amiga Hunk Executable Disassembly".to_string(),
            Some("") => "; Amiga Object File Disassembly".to_string(),
            Some(name) => format!("; Amiga Object File Disassembly: unit {name}"),
        });
        out.push(format!("; Hunks: {}", hunk_file.hunks.len()));
        out.push(String::new());
        for hunk in &self.hunks {
            write_header(&mut out, hunk.hunk);
            write_hunk(&mut out, hunk);
        }
        out.lines
    }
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
    let exported = hunk.symbols.iter().filter(|symbol| symbol.exported);
    let exported = exported.map(|symbol| &symbol.name);
    let absolute = hunk.absolute_symbols.iter();
    for name in exported.chain(absolute.map(|symbol| &symbol.name)) {
        out.push(format!("xdef {name}"));
    }
    let mut external: BTreeMap<&str, Option<u32>> = BTreeMap::new();
    for reference in &hunk.external_references {
        let common_size = external.entry(&reference.name).or_default();
        *common_size = (*common_size).max(reference.common_size);
    }
    for (name, common_size) in external {
        out.push(match common_size {
            Some(size) => format!("xref {name}  ; common, {size} bytes"),
            None => format!("xref {name}"),
        });
    }
    for symbol in &hunk.absolute_symbols {
        out.push(format!("{} equ {}", symbol.name, symbol.value));
    }
    out.push(String::new());
}

fn write_hunk(out: &mut Writer<'_>, disassembled: &DisassembledHunk<'_>) {
    for row in &disassembled.rows {
        if let Some(function) = &row.function {
            write_function(out, disassembled.hunk.index, function);
        }
        for name in &row.labels {
            out.push(format!("{name}:"));
        }
        for (name, position) in &row.inner_symbols {
            out.push(format!("{name} equ {position}"));
        }
        let text = out.row(row);
        out.push(text);
    }
    for name in &disassembled.end_labels {
        out.push(format!("{name}:"));
    }
}

/// Say that a function starts here, and what calls it.
fn write_function(out: &mut Writer<'_>, hunk: usize, function: &Function) {
    let callers = function.callers.iter().map(|caller| match caller.hunk {
        same if same == hunk => format!("{:08X}", caller.offset),
        other => format!("hunk {other} {:08X}", caller.offset),
    });
    let callers: Vec<String> = callers.collect();
    let mut title = if function.entry {
        "; Program entry".to_string()
    } else {
        "; Function".to_string()
    };
    if function.exported {
        title.push_str(", exported");
    }
    if function.address_taken {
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
        let text = escape_controls(&text);
        let text = if self.options.show_line_numbers {
            format!("{line_number:5}  {text}")
        } else {
            text.into_owned()
        };
        self.lines.push(ListingLine { line_number, text });
    }

    fn row(&self, row: &Row<'_>) -> String {
        let mut parts = Vec::new();
        if self.options.show_addresses {
            parts.push(format!("{:08X}", row.offset));
        }
        if self.options.show_hex {
            let hex: String = match row.kind {
                // Text is readable without its hex
                RowKind::Text | RowKind::Fill => String::new(),
                _ => row.bytes.iter().map(|b| format!("{b:02X}")).collect(),
            };
            parts.push(format!("{hex:<20}"));
        }
        if row.operands.is_empty() {
            parts.push(format!("{:<8}", row.mnemonic));
        } else {
            parts.push(format!("{:<8} {}", row.mnemonic, row.operands));
        }
        if !row.comments.is_empty() {
            parts.push(format!("; {}", row.comments.join(", ")));
        }
        parts.join("  ")
    }
}
