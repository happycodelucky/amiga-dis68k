//! Divides each hunk into the pieces that a listing prints as lines.

use std::collections::{BTreeMap, BTreeSet};

use crate::analysis::flow::{Flow, JumpOffset};
use crate::analysis::strings::StringFinder;
use crate::hunk::types::{Hunk, HunkFile, HunkType};
use crate::m68k::instruction::Instruction;
use crate::symbols::references::{
    operand_reference, read_pointer, HunkAddress, Reference, Relocations, Site,
};

use super::formatter::OperandPart;

/// The fewest equal bytes that are worth printing as one line.
const SHORTEST_FILL: usize = 16;

/// One line of a hunk's contents.
pub(crate) struct Item<'a> {
    pub offset: u32,
    pub len: u32,
    pub kind: ItemKind<'a>,
}

pub(crate) enum ItemKind<'a> {
    Instruction(&'a Instruction),
    /// An entry in a jump table.
    Offset(JumpOffset),
    /// Numbers, possibly relocated. Those can lie in memory that the file
    /// reserves without giving its contents.
    Long,
    Word,
    Byte,
    /// One byte repeated.
    Fill,
    /// Text, and the number of zero bytes that follow it on the same line.
    Text {
        zeros: u32,
    },
    /// Memory that the file reserves without giving its contents.
    Reserved,
}

pub(crate) struct HunkLayout<'a> {
    pub items: Vec<Item<'a>>,
    pub relocations: &'a Relocations,
    /// Offsets in this hunk that the program refers to, and its symbols.
    pub targets: BTreeSet<u32>,
    /// Size in memory, including reserved space.
    pub end: u32,
}

/// Lay out every hunk, and list everything the program refers to.
///
/// Data is divided wherever something refers to it. Without `symbols` there
/// are no references, and symbols are ignored.
pub(crate) fn lay_out<'a>(
    file: &HunkFile,
    relocations: &'a [Relocations],
    flow: &'a Flow,
    symbols: bool,
) -> (Vec<HunkLayout<'a>>, Vec<Reference>) {
    let mut layouts: Vec<HunkLayout> = file
        .hunks
        .iter()
        .zip(relocations)
        .map(|(hunk, relocations)| HunkLayout {
            items: Vec::new(),
            relocations,
            targets: BTreeSet::new(),
            end: hunk.alloc_size.max(hunk.data.len() as u32),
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
        for (hunk, relocations) in file.hunks.iter().zip(relocations) {
            collect_references(hunk, relocations, flow, &mut references);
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
        lay_out_stored(hunk, flow, layout);
        lay_out_reserved(hunk, layout);
    }

    (layouts, references)
}

/// Every address in a hunk.
fn in_hunk(hunk: &Hunk) -> std::ops::RangeInclusive<HunkAddress> {
    let at = |offset| HunkAddress {
        hunk: hunk.index,
        offset,
    };
    at(0)..=at(u32::MAX)
}

fn collect_references(
    hunk: &Hunk,
    relocations: &Relocations,
    flow: &Flow,
    references: &mut Vec<Reference>,
) {
    // Outside instructions, every relocated field is a pointer
    let mut pointers = relocations.offsets_from(0).peekable();
    let mut pointers_before = |end: u32, references: &mut Vec<Reference>| {
        while let Some(at) = pointers.next_if(|&at| at < end) {
            references.extend(read_pointer(&hunk.data, at, relocations));
        }
    };
    for (at, inst) in flow.instructions.range(in_hunk(hunk)) {
        pointers_before(at.offset, references);
        let parts = (0..inst.operands.len()).flat_map(|i| OperandPart::ALL.map(|part| (i, part)));
        references.extend(parts.filter_map(|(index, part)| {
            operand_reference(inst, index, part, hunk.index, relocations)
        }));
        // Skip the ones in this instruction
        pointers_before(at.offset + u32::from(inst.size_bytes), &mut Vec::new());
    }
    pointers_before(u32::MAX, references);

    let offsets = flow.offsets.range(in_hunk(hunk));
    references.extend(
        offsets
            .flat_map(|(_, entry)| [Reference::local(entry.target), Reference::local(entry.base)]),
    );
}

/// Divide the contents that the file stores.
fn lay_out_stored<'a>(hunk: &Hunk, flow: &'a Flow, layout: &mut HunkLayout<'a>) {
    let instructions = flow
        .instructions
        .range(in_hunk(hunk))
        .map(|(at, inst)| Item {
            offset: at.offset,
            len: inst.size_bytes.into(),
            kind: ItemKind::Instruction(inst),
        });
    let offsets = flow.offsets.range(in_hunk(hunk)).map(|(at, &entry)| Item {
        offset: at.offset,
        len: 2,
        kind: ItemKind::Offset(entry),
    });
    let mut known: Vec<Item> = instructions.chain(offsets).collect();
    known.sort_by_key(|item| item.offset);

    let mut data = DataLayout {
        data: &hunk.data,
        relocations: layout.relocations,
        targets: &layout.targets,
        strings: StringFinder::new(&hunk.data),
        items: Vec::with_capacity(known.len()),
    };
    let mut offset = 0;
    for item in known {
        data.lay_out(offset, item.offset);
        offset = item.offset + item.len;
        data.items.push(item);
    }
    data.lay_out(offset, hunk.data.len() as u32);
    layout.items = data.items;
}

/// The item for a relocated field.
fn field<'a>(site: Site) -> (ItemKind<'a>, usize) {
    match site.width {
        1 => (ItemKind::Byte, 1),
        2 => (ItemKind::Word, 2),
        _ => (ItemKind::Long, 4),
    }
}

struct DataLayout<'a, 'b> {
    data: &'b [u8],
    relocations: &'b Relocations,
    targets: &'b BTreeSet<u32>,
    strings: StringFinder<'b>,
    items: Vec<Item<'a>>,
}

impl DataLayout<'_, '_> {
    /// Divide the bytes from `start` to `end`, which are not instructions.
    fn lay_out(&mut self, start: u32, end: u32) {
        let end = end as usize;
        let mut offset = start as usize;
        // End of a string that a label has divided
        let mut open_string: Option<usize> = None;

        while offset < end {
            let at = offset as u32;
            let next_target = self.targets.range(at + 1..).next().copied();
            let next_site = self.relocations.next_after(at);
            // The next line has to start here at the latest
            let limit = [next_target, next_site]
                .into_iter()
                .flatten()
                .map(|next| next as usize)
                .fold(end, usize::min);

            // A string cannot contain a pointer or run into an instruction
            let string_limit = next_site.map_or(end, |site| end.min(site as usize));
            let string_end = open_string.take().or_else(|| {
                self.strings
                    .find(offset)
                    .filter(|&zero| zero < string_limit)
            });

            let (kind, len) = if let Some(site) = self.relocations.get(at) {
                field(site)
            } else if let Some(zero) = string_end {
                if limit <= zero {
                    open_string = Some(zero);
                    (ItemKind::Text { zeros: 0 }, limit - offset)
                } else {
                    // Show a zero byte that pads the string to an even length.
                    // Any other value there is real data and gets its own line.
                    let next = zero + 1;
                    let padded = next % 2 != 0 && next < limit && self.data[next] == 0;
                    let zeros = 1 + u32::from(padded);
                    (ItemKind::Text { zeros }, zero - offset + zeros as usize)
                }
            } else {
                let value = self.data[offset];
                let line = &self.data[offset..limit];
                let same = line.iter().take_while(|&&byte| byte == value).count();
                if same >= SHORTEST_FILL {
                    (ItemKind::Fill, same)
                } else if offset.is_multiple_of(4) && line.len() >= 4 {
                    (ItemKind::Long, 4)
                } else if offset.is_multiple_of(2) && line.len() >= 2 {
                    (ItemKind::Word, 2)
                } else {
                    (ItemKind::Byte, 1)
                }
            };
            self.items.push(Item {
                offset: at,
                len: len as u32,
                kind,
            });
            offset += len;
        }
    }
}

/// Add lines for the memory beyond the stored contents.
fn lay_out_reserved(hunk: &Hunk, layout: &mut HunkLayout<'_>) {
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
        let (kind, len) = if let Some(site) = layout.relocations.get(offset) {
            let (kind, len) = field(site);
            (kind, len as u32)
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
