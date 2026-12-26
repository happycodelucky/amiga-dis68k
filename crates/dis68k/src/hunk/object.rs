//! Parses object files and link libraries.
//!
//! An object file is a series of units, each with hunks numbered from 0. A
//! link library made of plain units has the same format. The other kind of
//! library (HUNK_LIB) holds the hunks of all units one after the other, and an
//! index says which belong together and what they define.

use std::collections::BTreeMap;

use super::error::HunkError;
use super::parser::{
    check_relocations, longs_to_bytes, name_last_hunk, parse_reloc32_short, parse_relocations,
    parse_symbols, Cursor,
};
use super::types::*;

/// Entry types in HUNK_EXT.
mod ext_ids {
    pub const SYMB: u8 = 0;
    pub const DEF: u8 = 1;
    pub const ABS: u8 = 2;
    /// From here on, entries are references instead of definitions.
    pub const FIRST_REFERENCE: u8 = 128;
}

/// How many bytes of names a HUNK_INDEX can use in total, for each byte of its
/// own size. A field that uses a name takes at least 6 bytes.
const NAME_BYTES_PER_INDEX_BYTE: usize = 64;

/// Parse an object file or a link library into its units.
///
/// Each unit is like a small program: [`disassemble`](crate::disassemble) and
/// [`generate_listing`](crate::generate_listing) take one at a time.
pub fn parse_object_file(data: &[u8]) -> Result<Vec<HunkFile>, HunkError> {
    match FileKind::of(data) {
        Some(FileKind::Object | FileKind::LinkLibrary) => {}
        _ => {
            return Err(HunkError::BadMagic {
                found: Cursor::new(data).read_u32_be()?,
            })
        }
    }
    let mut cursor = Cursor::new(data);
    let mut units = Vec::new();
    while cursor.remaining() >= 4 {
        let offset = cursor.position();
        match cursor.read_u32_be()? {
            hunk_ids::HUNK_UNIT => {
                let name = cursor.read_amiga_string()?;
                units.push(parse_unit(&mut cursor, name, None)?);
            }
            hunk_ids::HUNK_LIB => {
                let size = longs_to_bytes(cursor.read_u32_be()?);
                let start = cursor.position();
                cursor.skip(size)?;
                let body = &data[..cursor.position()];
                let next = cursor.read_u32_be()?;
                if next != hunk_ids::HUNK_INDEX {
                    return Err(HunkError::InvalidValue {
                        context: "hunk type after HUNK_LIB",
                        value: next,
                    });
                }
                let size = longs_to_bytes(cursor.read_u32_be()?);
                let index = cursor.read_bytes(size)?;
                parse_library(body, start, index, &mut units)?;
            }
            raw => return Err(HunkError::UnknownHunkType { raw, offset }),
        }
    }
    Ok(units)
}

/// Parse the hunks of one unit. It ends after `count` hunks, or where the next
/// unit starts.
fn parse_unit(
    cursor: &mut Cursor<'_>,
    mut name: String,
    count: Option<usize>,
) -> Result<HunkFile, HunkError> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut warnings = Vec::new();
    let mut hunk_open = false;
    let mut pending_name: Option<String> = None;

    while cursor.remaining() >= 4 && count.is_none_or(|count| hunk_open || hunks.len() < count) {
        let offset = cursor.position();
        let raw = cursor.read_u32_be()?;
        let unknown = HunkError::UnknownHunkType { raw, offset };
        let Some(hunk_type) = HunkType::from_raw(raw) else {
            // Contents for a PowerPC cannot be skipped, because relocations
            // refer to hunks by number
            let is_skippable = raw & hunk_ids::ADVISORY_FLAG != 0
                || (raw & hunk_ids::ID_MASK > hunk_ids::HUNK_ABSRELOC16
                    && raw & hunk_ids::ID_MASK != hunk_ids::HUNK_PPC_CODE);
            if !is_skippable {
                return Err(unknown);
            }
            let size = longs_to_bytes(cursor.read_u32_be()?);
            cursor.skip(size)?;
            warnings.push(HunkWarning::SkippedUnknownHunk { raw, offset });
            continue;
        };

        use RelocationKind::{Absolute, DataRelative, PcRelative};
        match hunk_type {
            // The next unit
            HunkType::Unit | HunkType::Lib if count.is_none() => {
                cursor.rewind(offset);
                break;
            }
            // Libraries leave this out, because the index has the name
            HunkType::Unit if hunks.is_empty() => {
                let own = cursor.read_amiga_string()?;
                if name.is_empty() {
                    name = own;
                }
            }
            HunkType::Code | HunkType::Data | HunkType::Bss => {
                let memory_type = match MemoryType::from_flags(raw) {
                    // The type of memory follows
                    MemoryType::Extended(_) => MemoryType::Extended(cursor.read_u32_be()?),
                    memory_type => memory_type,
                };
                let longs = cursor.read_u32_be()?;
                let data = match hunk_type {
                    HunkType::Bss => Vec::new(),
                    _ => cursor.read_bytes(longs_to_bytes(longs))?.to_vec(),
                };
                hunks.push(Hunk {
                    index: hunks.len(),
                    hunk_type,
                    memory_type,
                    alloc_size: longs.saturating_mul(4),
                    data,
                    relocations: Vec::new(),
                    symbols: Vec::new(),
                    absolute_symbols: Vec::new(),
                    external_references: Vec::new(),
                    name: pending_name.take(),
                    debug_data: None,
                });
                hunk_open = true;
            }
            HunkType::Reloc32 => parse_relocations(cursor, &mut hunks, Absolute, 4)?,
            HunkType::AbsReloc16 => parse_relocations(cursor, &mut hunks, Absolute, 2)?,
            HunkType::RelReloc32 => parse_relocations(cursor, &mut hunks, PcRelative, 4)?,
            HunkType::RelReloc16 => parse_relocations(cursor, &mut hunks, PcRelative, 2)?,
            HunkType::RelReloc8 => parse_relocations(cursor, &mut hunks, PcRelative, 1)?,
            // Unlike in an executable, this is what its name says
            HunkType::DReloc32 => parse_relocations(cursor, &mut hunks, DataRelative, 4)?,
            HunkType::DReloc16 => parse_relocations(cursor, &mut hunks, DataRelative, 2)?,
            HunkType::DReloc8 => parse_relocations(cursor, &mut hunks, DataRelative, 1)?,
            HunkType::Reloc32Short => parse_reloc32_short(cursor, &mut hunks, Absolute)?,
            HunkType::Symbol => parse_symbols(cursor, &mut hunks)?,
            HunkType::Ext => parse_ext(cursor, hunks.last_mut(), &mut warnings)?,
            HunkType::Debug => {
                let size = longs_to_bytes(cursor.read_u32_be()?);
                let debug_data = cursor.read_bytes(size)?.to_vec();
                if let Some(hunk) = hunks.last_mut() {
                    hunk.debug_data = Some(debug_data);
                }
            }
            HunkType::Name => pending_name = Some(cursor.read_amiga_string()?),
            HunkType::End => {
                if hunk_open {
                    name_last_hunk(&mut hunks, &mut pending_name);
                }
                hunk_open = false;
            }
            HunkType::Header
            | HunkType::Overlay
            | HunkType::Break
            | HunkType::Unit
            | HunkType::Lib
            | HunkType::Index => return Err(unknown),
        }
    }
    if hunk_open {
        name_last_hunk(&mut hunks, &mut pending_name);
    }
    if let Some(expected) = count.filter(|&count| count != hunks.len()) {
        return Err(HunkError::HunkCountMismatch {
            expected,
            found: hunks.len(),
        });
    }

    for hunk in &mut hunks {
        merge_symbols(&mut hunk.symbols);
    }
    let last_hunk = hunks.len().saturating_sub(1) as u32;
    check_relocations(&hunks, 0, last_hunk, &mut warnings);
    Ok(HunkFile {
        unit: Some(name),
        hunks,
        first_hunk: 0,
        last_hunk,
        warnings,
    })
}

/// Parse HUNK_EXT: what a hunk defines for other units, and what it needs
/// from them.
fn parse_ext(
    cursor: &mut Cursor<'_>,
    mut hunk: Option<&mut Hunk>,
    warnings: &mut Vec<HunkWarning>,
) -> Result<(), HunkError> {
    loop {
        // The type is in the top byte, and the length of the name below it
        let header = cursor.read_u32_be()?;
        if header == 0 {
            return Ok(());
        }
        let raw_type = (header >> 24) as u8;
        let name = cursor.read_name(header & 0x00FF_FFFF)?;

        if raw_type < ext_ids::FIRST_REFERENCE {
            let value = cursor.read_u32_be()?;
            let Some(hunk) = hunk.as_deref_mut() else {
                continue;
            };
            match raw_type {
                ext_ids::SYMB | ext_ids::DEF => hunk.symbols.push(Symbol {
                    name,
                    value,
                    exported: raw_type == ext_ids::DEF,
                }),
                ext_ids::ABS => hunk.absolute_symbols.push(AbsoluteSymbol {
                    name,
                    value: value as i32,
                }),
                // EXT_RES has been obsolete since AmigaOS 2.0
                _ => {}
            }
            continue;
        }

        use RelocationKind::{Absolute, DataRelative, PcRelative};
        let (form, is_common) = match raw_type {
            129 => (Some((Absolute, 4)), false),
            130 => (Some((Absolute, 4)), true),
            131 => (Some((PcRelative, 2)), false),
            132 => (Some((PcRelative, 1)), false),
            133 => (Some((DataRelative, 4)), false),
            134 => (Some((DataRelative, 2)), false),
            135 => (Some((DataRelative, 1)), false),
            136 => (Some((PcRelative, 4)), false),
            137 => (Some((PcRelative, 4)), true),
            138 => (Some((Absolute, 2)), false),
            139 => (Some((Absolute, 1)), false),
            // Extensions for the compiler vbcc
            208 => (Some((DataRelative, 4)), true),
            209 => (Some((DataRelative, 2)), true),
            210 => (Some((DataRelative, 1)), true),
            _ => (None, false),
        };
        let common_size = match is_common {
            true => Some(cursor.read_u32_be()?),
            false => None,
        };
        let count = cursor.read_u32_be()?;
        let offsets = cursor.read_longs(count)?;
        let Some(hunk) = hunk.as_deref_mut() else {
            continue;
        };
        match form {
            Some((kind, width)) => hunk.external_references.push(ExternalReference {
                name,
                kind,
                width,
                common_size,
                offsets,
            }),
            None => warnings.push(HunkWarning::SkippedReference {
                hunk: hunk.index,
                raw_type,
            }),
        }
    }
}

/// Remove symbols that are listed twice. A symbol that is exported is often in
/// HUNK_SYMBOL as well.
fn merge_symbols(symbols: &mut Vec<Symbol>) {
    let mut first: BTreeMap<(u32, String), usize> = BTreeMap::new();
    let mut merged: Vec<Symbol> = Vec::with_capacity(symbols.len());
    for symbol in symbols.drain(..) {
        let key = (symbol.value, symbol.name.clone());
        match first.get(&key) {
            Some(&at) => merged[at].exported |= symbol.exported,
            None => {
                first.insert(key, merged.len());
                merged.push(symbol);
            }
        }
    }
    *symbols = merged;
}

/// Parse the units of a HUNK_LIB. `body` is the file up to the end of their
/// hunks, which begin at `start`.
///
/// Everything in the index is 16 bits wide. It starts with the names, and
/// other fields refer to them by position.
fn parse_library(
    body: &[u8],
    start: usize,
    index: &[u8],
    units: &mut Vec<HunkFile>,
) -> Result<(), HunkError> {
    let mut cursor = Cursor::new(index);
    let names_size = usize::from(cursor.read_u16_be()?);
    let names = cursor.read_bytes(names_size)?;
    // Fields can share a name. Many copies of a long one could make a small
    // file very large
    let mut name_bytes_left = index.len().saturating_mul(NAME_BYTES_PER_INDEX_BYTE);
    let mut name_at = |offset: u16| {
        let rest = names.get(usize::from(offset)..).unwrap_or_default();
        let length = rest.iter().position(|&byte| byte == 0);
        let name = &rest[..length.unwrap_or(rest.len())];
        name_bytes_left =
            name_bytes_left
                .checked_sub(name.len())
                .ok_or(HunkError::InvalidValue {
                    context: "name that HUNK_INDEX repeats too often",
                    value: offset.into(),
                })?;
        Ok(String::from_utf8_lossy(name).into_owned())
    };

    let mut bytes_left = body.len() - start;
    // The last word can be padding
    while cursor.remaining() > 2 {
        let name = name_at(cursor.read_u16_be()?)?;
        let offset = longs_to_bytes(cursor.read_u16_be()?.into());
        let count = usize::from(cursor.read_u16_be()?);
        let mut hunks = Cursor::new(body);
        hunks.rewind(start);
        hunks.skip(offset)?;
        let unit_start = hunks.position();
        let mut unit = parse_unit(&mut hunks, name, Some(count))?;
        // Units that share hunks could make a small file very large
        bytes_left = bytes_left
            .checked_sub(hunks.position() - unit_start)
            .ok_or(HunkError::InvalidValue {
                context: "overlapping units in HUNK_INDEX",
                value: offset as u32,
            })?;

        for hunk in &mut unit.hunks {
            let name = name_at(cursor.read_u16_be()?)?;
            if hunk.name.is_none() && !name.is_empty() {
                hunk.name = Some(name);
            }
            // The size and type, which the hunk itself has too
            cursor.skip(4)?;
            // Names of the external references, also in the hunk
            let references = usize::from(cursor.read_u16_be()?);
            cursor.skip(references * 2)?;
            // The hunk leaves its definitions to the index
            for _ in 0..cursor.read_u16_be()? {
                let name = name_at(cursor.read_u16_be()?)?;
                let low = u32::from(cursor.read_u16_be()?);
                let packed = cursor.read_u16_be()?;
                // Bit 6 is the sign, and the high byte is bits 23-16
                match (packed & 0xBF) as u8 {
                    ext_ids::DEF => hunk.symbols.push(Symbol {
                        name,
                        value: low,
                        exported: true,
                    }),
                    ext_ids::ABS => {
                        let sign = if packed & 0x40 != 0 { 0xFF00_0000 } else { 0 };
                        let high = u32::from(packed & 0xFF00) << 8;
                        hunk.absolute_symbols.push(AbsoluteSymbol {
                            name,
                            value: (sign | high | low) as i32,
                        });
                    }
                    _ => {
                        return Err(HunkError::InvalidValue {
                            context: "definition type in HUNK_INDEX",
                            value: packed.into(),
                        })
                    }
                }
            }
            merge_symbols(&mut hunk.symbols);
        }
        units.push(unit);
    }
    Ok(())
}
