//! Finds the addresses that instructions and relocated pointers refer to.

use std::collections::BTreeMap;

use crate::hunk::types::Hunk;
use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Operand, Size};
use crate::output::formatter::OperandPart;

/// A location in a loaded program: a byte offset within one hunk.
///
/// Hunks are loaded separately, so an offset means nothing without its hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HunkAddress {
    /// The loader's hunk number, as in [`Hunk::index`].
    pub hunk: usize,
    pub offset: u32,
}

/// Something that refers to a location in a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reference {
    pub hunk: usize,
    /// Compilers do point before or past a hunk, so this can be out of range.
    pub offset: i64,
    /// The loader patches this reference, so it is certain to be an address.
    pub relocated: bool,
}

impl Reference {
    /// A location that the program works out for itself.
    pub fn local(location: HunkAddress) -> Self {
        Reference {
            hunk: location.hunk,
            offset: location.offset.into(),
            relocated: false,
        }
    }
}

/// A longword that the loader adds a hunk's address to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Site {
    /// The hunk it points into.
    pub hunk: usize,
    /// The result is relative to the longword itself.
    pub pc_relative: bool,
}

impl Site {
    /// The location meant by `value`, the longword stored in the file.
    pub fn target(self, value: u32) -> Reference {
        Reference {
            hunk: self.hunk,
            // An offset before the hunk is stored as a negative number
            offset: i64::from(value as i32),
            relocated: true,
        }
    }
}

/// The relocated longwords of one hunk, by offset.
#[derive(Debug, Default)]
pub(crate) struct Relocations {
    sites: BTreeMap<u32, Site>,
}

impl Relocations {
    pub fn from_hunk(hunk: &Hunk) -> Self {
        // Memory that is reserved but not stored can be relocated too
        let size = hunk.data.len().max(hunk.alloc_size as usize);
        let mut sites = BTreeMap::new();
        for reloc in &hunk.relocations {
            let site = Site {
                hunk: reloc.target_hunk as usize,
                pc_relative: reloc.pc_relative,
            };
            // The parser has already warned about offsets outside the hunk
            let inside = reloc.offsets.iter().filter(|&&at| at as usize + 4 <= size);
            sites.extend(inside.map(|&at| (at, site)));
        }
        Relocations { sites }
    }

    pub fn get(&self, offset: u32) -> Option<Site> {
        self.sites.get(&offset).copied()
    }

    pub fn contains(&self, offset: u32) -> bool {
        self.sites.contains_key(&offset)
    }

    /// Every relocated offset from `start` on, in order.
    pub fn offsets_from(&self, start: u32) -> impl Iterator<Item = u32> + '_ {
        self.sites.range(start..).map(|(&offset, _)| offset)
    }

    /// The first relocated offset after `offset`.
    pub fn next_after(&self, offset: u32) -> Option<u32> {
        self.sites.range(offset + 1..).next().map(|(&site, _)| site)
    }

    /// Whether any of the `len` bytes at `offset` is relocated.
    pub fn overlap(&self, offset: u32, len: u32) -> bool {
        let first = offset.saturating_sub(3);
        self.sites.range(first..offset + len).next().is_some()
    }

    /// Whether any part of an instruction is relocated.
    pub fn touch(&self, inst: &Instruction) -> bool {
        self.sites_in(inst).next().is_some()
    }

    /// Whether every relocation in an instruction falls on a longword in one
    /// of its operands. If not, the bytes are data that happen to decode.
    pub fn fit(&self, inst: &Instruction) -> bool {
        self.sites_in(inst).all(|site| {
            (0..inst.operands.len())
                .flat_map(|index| OperandPart::ALL.map(|part| (index, part)))
                .filter_map(|(index, part)| operand_longword(inst, index, part))
                .any(|(operand_site, _)| operand_site == site)
        })
    }

    fn sites_in(&self, inst: &Instruction) -> impl Iterator<Item = u32> + '_ {
        let end = inst.address + u32::from(inst.size_bytes);
        self.sites.range(inst.address..end).map(|(&site, _)| site)
    }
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

/// What part of operand `index` of an instruction in hunk `hunk` refers to.
///
/// An absolute address counts only if it is relocated. Without a relocation it
/// is a fixed location such as a hardware register.
pub(crate) fn operand_reference(
    inst: &Instruction,
    index: usize,
    part: OperandPart,
    hunk: usize,
    relocations: &Relocations,
) -> Option<Reference> {
    let local = match part {
        OperandPart::Main => pc_displacement(inst, index),
        OperandPart::Outer => None,
    };

    if let Some((at, value)) = operand_longword(inst, index, part) {
        if let Some(site) = relocations.get(at) {
            let mut target = site.target(value);
            return match local {
                // The CPU adds the PC, but the loader subtracted the address
                // of the longword, which can be further on
                Some((pc, _)) if site.pc_relative => {
                    target.offset += pc - i64::from(at);
                    Some(target)
                }
                None if !site.pc_relative => Some(target),
                // The operand does not form an address in a known hunk
                _ => None,
            };
        }
    }

    let (pc, displacement) = local?;
    Some(Reference {
        hunk,
        offset: pc + displacement,
        relocated: false,
    })
}

/// The PC and displacement that a PC-relative operand adds together.
fn pc_displacement(inst: &Instruction, index: usize) -> Option<(i64, i64)> {
    let after_opcode = i64::from(inst.address) + 2;
    let ea = match inst.operands.get(index)? {
        Operand::Displacement8(d) => return Some((after_opcode, i64::from(*d))),
        Operand::Displacement16(d) => return Some((after_opcode, i64::from(*d))),
        Operand::Displacement32(d) => return Some((after_opcode, i64::from(*d))),
        Operand::Ea(ea) => ea,
        _ => return None,
    };
    let displacement = match ea {
        EffectiveAddress::PcDisplacement(d) => i64::from(*d),
        EffectiveAddress::PcIndex { displacement, .. } => i64::from(*displacement),
        EffectiveAddress::PcBaseDisplacement {
            base_suppressed: false,
            base_disp,
            ..
        }
        | EffectiveAddress::PcMemoryIndirectPost {
            base_suppressed: false,
            base_disp,
            ..
        }
        | EffectiveAddress::PcMemoryIndirectPre {
            base_suppressed: false,
            base_disp,
            ..
        } => i64::from(*base_disp),
        _ => return None,
    };
    // The PC is the address of the operand's first extension word
    let extension = (*inst.extension_offsets.get(index)?)?;
    let pc = i64::from(inst.address) + i64::from(extension);
    Some((pc, displacement))
}

/// The hunk offset and value of the longword in part of an operand, if that
/// part is a longword.
fn operand_longword(inst: &Instruction, index: usize, part: OperandPart) -> Option<(u32, u32)> {
    let operand = inst.operands.get(index)?;
    if let (Operand::Displacement32(value), OperandPart::Main) = (operand, part) {
        return Some((inst.address + 2, *value as u32));
    }
    let Operand::Ea(ea) = operand else {
        return None;
    };
    let extension = (*inst.extension_offsets.get(index)?)?;
    let at = inst.address + u32::from(extension);

    let (base_disp, outer_disp) = match ea {
        EffectiveAddress::AbsoluteLong(value) if part == OperandPart::Main => {
            return Some((at, *value));
        }
        EffectiveAddress::Immediate(value) if part == OperandPart::Main => {
            return (inst.size == Some(Size::Long)).then_some((at, *value));
        }
        EffectiveAddress::AddressBaseDisplacement { base_disp, .. }
        | EffectiveAddress::PcBaseDisplacement { base_disp, .. } => (*base_disp, 0),
        EffectiveAddress::AddressMemoryIndirectPost {
            base_disp,
            outer_disp,
            ..
        }
        | EffectiveAddress::AddressMemoryIndirectPre {
            base_disp,
            outer_disp,
            ..
        }
        | EffectiveAddress::PcMemoryIndirectPost {
            base_disp,
            outer_disp,
            ..
        }
        | EffectiveAddress::PcMemoryIndirectPre {
            base_disp,
            outer_disp,
            ..
        } => (*base_disp, *outer_disp),
        _ => return None,
    };

    // In the full extension word, bits 5-4 give the size of the base
    // displacement and bits 1-0 that of the outer one: 2 is word, 3 is long
    let format = inst.raw_bytes.get(usize::from(extension) + 1)?;
    let base_size = (format >> 4) & 3;
    match part {
        OperandPart::Main => (base_size == 3).then_some((at + 2, base_disp as u32)),
        OperandPart::Outer => {
            let base_len = match base_size {
                2 => 2,
                3 => 4,
                _ => 0,
            };
            (format & 3 == 3).then_some((at + 2 + base_len, outer_disp as u32))
        }
    }
}
