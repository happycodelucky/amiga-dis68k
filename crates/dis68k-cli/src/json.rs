//! Writes a program's structure and disassembly as JSON.
//!
//! The README describes the fields.

use std::fmt::Write as _;

use dis68k::{
    Disassembly, Function, Hunk, HunkAddress, HunkFile, HunkType, RelocationKind, Row, RowKind,
};

/// The hunks of a file, without their contents.
pub fn structure(file: &HunkFile) -> String {
    let hunks = file
        .hunks
        .iter()
        .map(|hunk| object(&hunk_fields(file, hunk)));
    program(file, hunks)
}

/// The hunks of a file, each with its disassembly.
pub fn disassembly(file: &HunkFile, disassembly: &Disassembly<'_>) -> String {
    let hunks = disassembly.hunks.iter().map(|part| {
        let mut fields = hunk_fields(file, part.hunk);
        let rows = lines(part.rows.iter().map(row));
        fields.push(("rows", rows));
        fields.push(("end_labels", strings(&part.end_labels)));
        object(&fields)
    });
    program(file, hunks)
}

/// An object file or link library, from the JSON of each unit.
pub fn units(units: Vec<String>) -> String {
    object(&[("units", lines(units.into_iter()))])
}

fn program(file: &HunkFile, hunks: impl Iterator<Item = String>) -> String {
    let warnings: Vec<_> = file.warnings.iter().map(|w| w.to_string()).collect();
    let mut fields = Vec::new();
    fields.extend(file.unit.as_deref().map(|name| ("name", string(name))));
    fields.push(("warnings", strings(&warnings)));
    fields.push(("hunks", lines(hunks)));
    object(&fields)
}

/// Some fields are only for the units of object files.
fn hunk_fields(file: &HunkFile, hunk: &Hunk) -> Vec<(&'static str, String)> {
    let is_unit = file.unit.is_some();
    let kind = match hunk.hunk_type {
        HunkType::Code => "code",
        HunkType::Data => "data",
        HunkType::Bss => "bss",
        other => other.name(),
    };
    let symbols = hunk.symbols.iter().map(|symbol| {
        let mut fields = vec![
            ("offset", symbol.value.to_string()),
            ("name", string(&symbol.name)),
        ];
        fields.extend(is_unit.then(|| ("exported", symbol.exported.to_string())));
        object(&fields)
    });
    let relocations = hunk.relocations.iter().map(|group| {
        let mut fields = vec![("target_hunk", group.target_hunk.to_string())];
        if is_unit {
            fields.extend(field_form(group.kind, group.width));
        } else {
            let pc_relative = group.kind == RelocationKind::PcRelative;
            fields.push(("pc_relative", pc_relative.to_string()));
        }
        fields.push(("offsets", array(group.offsets.iter().map(u32::to_string))));
        object(&fields)
    });
    let mut fields = vec![
        ("index", hunk.index.to_string()),
        ("type", string(kind)),
        ("memory", string(&hunk.memory_type.to_string())),
        ("name", hunk.name.as_deref().map_or("null".into(), string)),
        ("size", hunk.alloc_size.to_string()),
        ("stored_size", hunk.data.len().to_string()),
        ("has_debug_data", hunk.debug_data.is_some().to_string()),
        ("symbols", array(symbols)),
        ("relocations", array(relocations)),
    ];
    if is_unit {
        let absolute = hunk.absolute_symbols.iter().map(|symbol| {
            object(&[
                ("name", string(&symbol.name)),
                ("value", symbol.value.to_string()),
            ])
        });
        let external = hunk.external_references.iter().map(|reference| {
            let common_size = reference.common_size.map(|size| size.to_string());
            let mut fields = vec![("name", string(&reference.name))];
            fields.extend(field_form(reference.kind, reference.width));
            fields.push(("common_size", common_size.unwrap_or("null".into())));
            let offsets = reference.offsets.iter().map(u32::to_string);
            fields.push(("offsets", array(offsets)));
            object(&fields)
        });
        fields.push(("absolute_symbols", array(absolute)));
        fields.push(("external_references", array(external)));
    }
    fields
}

/// What a relocated field holds, and its size.
fn field_form(kind: RelocationKind, width: u8) -> [(&'static str, String); 2] {
    let kind = match kind {
        RelocationKind::Absolute => "absolute",
        RelocationKind::PcRelative => "pc_relative",
        RelocationKind::DataRelative => "data_relative",
    };
    [("kind", string(kind)), ("width", width.to_string())]
}

fn row(row: &Row<'_>) -> String {
    let kind = match row.kind {
        RowKind::Instruction => "instruction",
        RowKind::Data => "data",
        RowKind::Text => "text",
        RowKind::Fill => "fill",
        RowKind::Reserved => "reserved",
    };
    let bytes: String = match row.kind {
        // The operands say what is repeated
        RowKind::Fill => String::new(),
        _ => row.bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
    };
    let inner_symbols = row
        .inner_symbols
        .iter()
        .map(|(name, position)| object(&[("name", string(name)), ("position", string(position))]));
    object(&[
        ("offset", row.offset.to_string()),
        ("size", row.size.to_string()),
        ("kind", string(kind)),
        ("bytes", string(&bytes)),
        ("labels", strings(&row.labels)),
        ("inner_symbols", array(inner_symbols)),
        ("mnemonic", string(&row.mnemonic)),
        ("operands", string(&row.operands)),
        ("comments", strings(&row.comments)),
        ("unnamed_call", row.unnamed_call.to_string()),
        (
            "function",
            row.function.as_ref().map_or("null".into(), function),
        ),
    ])
}

fn function(function: &Function) -> String {
    object(&[
        ("entry", function.entry.to_string()),
        ("address_taken", function.address_taken.to_string()),
        ("callers", array(function.callers.iter().map(address))),
    ])
}

fn address(address: &HunkAddress) -> String {
    object(&[
        ("hunk", address.hunk.to_string()),
        ("offset", address.offset.to_string()),
    ])
}

/// An object, from names that need no escaping and values that are JSON.
fn object(fields: &[(&str, String)]) -> String {
    let fields = fields
        .iter()
        .map(|(name, value)| format!("\"{name}\":{value}"));
    format!("{{{}}}", fields.collect::<Vec<_>>().join(","))
}

fn array(values: impl Iterator<Item = String>) -> String {
    format!("[{}]", values.collect::<Vec<_>>().join(","))
}

/// An array with each value on a line of its own.
fn lines(values: impl Iterator<Item = String>) -> String {
    let values: Vec<_> = values.collect();
    if values.is_empty() {
        return "[]".to_string();
    }
    format!("[\n{}\n]", values.join(",\n"))
}

fn strings(values: &[String]) -> String {
    array(values.iter().map(|value| string(value)))
}

fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            // JSON allows some of these, but a terminal may act on them
            _ if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_escaped() {
        assert_eq!(string("plain"), r#""plain""#);
        assert_eq!(
            string("a\"b\\c\n\u{1b}é\u{9b}"),
            r#""a\"b\\c\u000a\u001bé\u009b""#
        );
        assert_eq!(strings(&[]), "[]");
    }
}
