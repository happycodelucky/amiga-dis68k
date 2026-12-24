//! Divides each hunk into the pieces that a listing prints as lines.

use std::collections::{BTreeMap, BTreeSet};

use crate::hunk::types::{Hunk, HunkFile, HunkType};
use crate::m68k::decode::{decode_instruction, DecodeError};
use crate::m68k::instruction::Instruction;
use crate::m68k::variants::CpuVariant;
use crate::symbols::references::{operand_reference, Reference, Relocations};

use super::formatter::OperandPart;

/// One line of a hunk's contents.
pub(crate) struct Item {
    pub offset: u32,
    pub len: u32,
    pub kind: ItemKind,
}

pub(crate) enum ItemKind {
    Instruction(Instruction),
    /// A word in a code hunk that is not an instruction.
    Word,
    /// A longword, possibly a relocated pointer. A pointer can lie in memory
    /// that the file reserves without giving its contents.
    Long,
    Byte,
    /// Text, and the number of zero bytes that follow it on the same line.
    Text {
        zeros: u32,
    },
    /// Memory that the file reserves without giving its contents.
    Reserved,
}

pub(crate) struct HunkLayout {
    pub items: Vec<Item>,
    pub relocations: Relocations,
    /// Offsets in this hunk that the program refers to, and its symbols.
    pub targets: BTreeSet<u32>,
    /// Size in memory, including reserved space.
    pub end: u32,
}

/// Lay out every hunk, and list everything the program refers to.
///
/// Data is divided wherever something refers to it. Without `symbols`,
/// relocations and symbols are ignored and there are no references.
pub(crate) fn lay_out(
    file: &HunkFile,
    cpu: CpuVariant,
    symbols: bool,
) -> (Vec<HunkLayout>, Vec<Reference>) {
    let mut layouts: Vec<HunkLayout> = file
        .hunks
        .iter()
        .map(|hunk| {
            let relocations = if symbols {
                Relocations::from_hunk(hunk)
            } else {
                Relocations::default()
            };
            let items = match hunk.hunk_type {
                HunkType::Code => lay_out_code(&hunk.data, &relocations, cpu),
                _ => Vec::new(),
            };
            HunkLayout {
                items,
                relocations,
                targets: BTreeSet::new(),
                end: hunk.alloc_size.max(hunk.data.len() as u32),
            }
        })
        .collect();

    let mut references = Vec::new();
    if symbols {
        let positions: BTreeMap<usize, usize> = file
            .hunks
            .iter()
            .enumerate()
            .map(|(position, hunk)| (hunk.index, position))
            .collect();
        for (hunk, layout) in file.hunks.iter().zip(&layouts) {
            collect_references(hunk, layout, &mut references);
        }
        for reference in &references {
            if let Some(&position) = positions.get(&reference.hunk) {
                let targets = &mut layouts[position].targets;
                targets.extend(u32::try_from(reference.offset).ok());
            }
        }
        for (hunk, layout) in file.hunks.iter().zip(&mut layouts) {
            layout.targets.extend(hunk.symbols.iter().map(|s| s.value));
        }
    }

    for (hunk, layout) in file.hunks.iter().zip(&mut layouts) {
        if hunk.hunk_type != HunkType::Code {
            layout.items = lay_out_data(&hunk.data, &layout.relocations, &layout.targets);
        }
        lay_out_reserved(hunk, layout);
    }

    (layouts, references)
}

fn collect_references(hunk: &Hunk, layout: &HunkLayout, references: &mut Vec<Reference>) {
    // Only code has been divided so far. After it, and in other hunks, every
    // relocated longword is a pointer.
    let mut end = 0;
    for item in &layout.items {
        match &item.kind {
            ItemKind::Instruction(inst) => {
                let parts =
                    (0..inst.operands.len()).flat_map(|i| OperandPart::ALL.map(|part| (i, part)));
                references.extend(parts.filter_map(|(index, part)| {
                    operand_reference(inst, index, part, hunk.index, &layout.relocations)
                }));
            }
            ItemKind::Long => {
                references.extend(read_pointer(&hunk.data, item.offset, &layout.relocations));
            }
            _ => {}
        }
        end = item.offset + item.len;
    }
    let pointers = layout.relocations.offsets_from(end);
    references.extend(pointers.filter_map(|at| read_pointer(&hunk.data, at, &layout.relocations)));
}

/// The big-endian longword at `offset`. Memory that is not stored is zero.
pub(crate) fn read_long(data: &[u8], offset: u32) -> u32 {
    let at = offset as usize;
    let byte = |i| data.get(at + i).copied().unwrap_or(0);
    u32::from_be_bytes([byte(0), byte(1), byte(2), byte(3)])
}

/// What the longword at `offset` points to, if it is relocated.
pub(crate) fn read_pointer(
    data: &[u8],
    offset: u32,
    relocations: &Relocations,
) -> Option<Reference> {
    let site = relocations.get(offset)?;
    Some(site.target(read_long(data, offset)))
}

fn lay_out_code(data: &[u8], relocations: &Relocations, cpu: CpuVariant) -> Vec<Item> {
    let mut items = Vec::new();
    let mut offset = 0usize;
    // Set when too few bytes are left for the next instruction
    let mut only_bytes = false;

    while offset < data.len() {
        let left = data.len() - offset;
        let kind = if relocations.contains(offset as u32) {
            // No opcode is relocated, so this is a pointer stored in the code
            ItemKind::Long
        } else if only_bytes {
            ItemKind::Byte
        } else {
            match decode_instruction(data, offset, 0, cpu) {
                Ok(inst) if relocations.fit(&inst) => ItemKind::Instruction(inst),
                Err(DecodeError::UnexpectedEof { .. }) => {
                    only_bytes = true;
                    ItemKind::Byte
                }
                _ if left >= 2 && !relocations.contains(offset as u32 + 1) => ItemKind::Word,
                _ => ItemKind::Byte,
            }
        };
        let len = match &kind {
            ItemKind::Instruction(inst) => u32::from(inst.size_bytes),
            ItemKind::Long => 4,
            ItemKind::Word => 2,
            _ => 1,
        };
        items.push(Item {
            offset: offset as u32,
            len,
            kind,
        });
        offset += len as usize;
    }
    items
}

fn lay_out_data(data: &[u8], relocations: &Relocations, targets: &BTreeSet<u32>) -> Vec<Item> {
    let mut items = Vec::new();
    let mut offset = 0usize;
    // End of a string that a label has divided
    let mut open_string: Option<usize> = None;

    while offset < data.len() {
        let at = offset as u32;
        let next_target = targets.range(at + 1..).next().copied();
        let next_site = relocations.next_after(at);
        // The next line has to start here at the latest
        let limit = [next_target, next_site]
            .into_iter()
            .flatten()
            .map(|next| next as usize)
            .fold(data.len(), usize::min);

        let string_end = open_string.take().or_else(|| {
            detect_string(data, offset)
                // A string cannot contain a pointer
                .filter(|&end| next_site.is_none_or(|site| site as usize > end))
        });

        let (kind, len) = if relocations.contains(at) {
            (ItemKind::Long, 4)
        } else if let Some(end) = string_end {
            if limit <= end {
                open_string = Some(end);
                (ItemKind::Text { zeros: 0 }, limit - offset)
            } else {
                // Show a zero byte that pads the string to an even length. Any
                // other value there is real data and gets its own line.
                let next = end + 1;
                let padded = next % 2 != 0 && next < limit && data[next] == 0;
                let zeros = 1 + u32::from(padded);
                (ItemKind::Text { zeros }, end - offset + zeros as usize)
            }
        } else if offset.is_multiple_of(4) && offset + 4 <= limit {
            (ItemKind::Long, 4)
        } else {
            (ItemKind::Byte, 1)
        };
        items.push(Item {
            offset: at,
            len: len as u32,
            kind,
        });
        offset += len;
    }
    items
}

/// Add lines for the memory beyond the stored contents.
fn lay_out_reserved(hunk: &Hunk, layout: &mut HunkLayout) {
    // A pointer can begin in the stored contents and end after them
    let stored_end = layout.items.last().map_or(0, |item| item.offset + item.len);
    let end = layout.end;
    if stored_end == end && hunk.hunk_type == HunkType::Bss {
        // Show that the hunk is empty
        layout.items.push(Item {
            offset: end,
            len: 0,
            kind: ItemKind::Reserved,
        });
    }

    let mut offset = stored_end;
    while offset < end {
        let (kind, len) = if layout.relocations.contains(offset) {
            (ItemKind::Long, 4)
        } else {
            let next_target = layout.targets.range(offset + 1..).next().copied();
            let next_pointer = layout.relocations.next_after(offset);
            let next = [next_target, next_pointer].into_iter().flatten();
            (ItemKind::Reserved, next.fold(end, u32::min) - offset)
        };
        layout.items.push(Item { offset, len, kind });
        offset += len;
    }
}

/// Find the end of a string at `offset`: at least 4 printable ASCII bytes
/// followed by a zero.
fn detect_string(data: &[u8], offset: usize) -> Option<usize> {
    let length = data[offset..]
        .iter()
        .position(|&byte| !(byte.is_ascii_graphic() || byte == b' '))?;
    let end = offset + length;
    (length >= 4 && data[end] == 0).then_some(end)
}
