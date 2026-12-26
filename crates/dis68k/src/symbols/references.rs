//! Finds the addresses that instructions and relocated pointers refer to.

use std::collections::BTreeMap;

use crate::hunk::types::{Hunk, RelocationKind};
use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Mnemonic, Operand, Size};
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
    /// The loader or linker patches this reference, so it is certain to be an
    /// address.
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

/// What an operand or a pointer refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target<'a> {
    Location(Reference),
    /// A symbol that another unit defines, and a distance from it.
    External(&'a str, i64),
}

impl Target<'_> {
    pub fn location(self) -> Option<Reference> {
        match self {
            Target::Location(reference) => Some(reference),
            Target::External(..) => None,
        }
    }

    fn moved(self, distance: i64) -> Self {
        match self {
            Target::Location(reference) => Target::Location(Reference {
                offset: reference.offset + distance,
                ..reference
            }),
            Target::External(name, offset) => Target::External(name, offset + distance),
        }
    }
}

/// A field that the loader or linker puts an address in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Site {
    base: SiteBase,
    pub kind: RelocationKind,
    /// Size in bytes: 1, 2 or 4.
    pub width: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SiteBase {
    Hunk(usize),
    /// Position in the hunk's external references.
    External(usize),
}

impl Site {
    /// Whether the field ends up with a whole address.
    pub fn is_address(self) -> bool {
        self.kind == RelocationKind::Absolute && self.width == 4
    }
}

/// The relocated fields of one hunk, by offset.
#[derive(Debug, Default)]
pub(crate) struct Relocations {
    sites: BTreeMap<u32, Site>,
    /// Names of the hunk's external references.
    externals: Vec<String>,
}

impl Relocations {
    pub fn from_hunk(hunk: &Hunk) -> Self {
        let mut sites = BTreeMap::new();
        let mut add = |base, kind, width: u8, offsets: &[u32]| {
            let site = Site {
                base,
                kind,
                width: width.into(),
            };
            // The parser has already warned about offsets outside the hunk
            let inside = offsets.iter().filter(|&&at| hunk.has_field(at, width));
            sites.extend(inside.map(|&at| (at, site)));
        };
        for reloc in &hunk.relocations {
            let base = SiteBase::Hunk(reloc.target_hunk as usize);
            add(base, reloc.kind, reloc.width, &reloc.offsets);
        }
        for (position, external) in hunk.external_references.iter().enumerate() {
            let base = SiteBase::External(position);
            add(base, external.kind, external.width, &external.offsets);
        }
        let externals = hunk.external_references.iter();
        Relocations {
            sites,
            externals: externals.map(|external| external.name.clone()).collect(),
        }
    }

    pub fn get(&self, offset: u32) -> Option<Site> {
        self.sites.get(&offset).copied()
    }

    /// What the field `site` refers to. `value` is what the file stores there.
    fn target(&self, site: Site, value: u32) -> Target<'_> {
        let signed = match site.width {
            1 => i64::from(value as u8 as i8),
            2 => i64::from(value as u16 as i16),
            _ => i64::from(value as i32),
        };
        match site.base {
            SiteBase::External(position) => Target::External(&self.externals[position], signed),
            SiteBase::Hunk(hunk) => Target::Location(Reference {
                hunk,
                // An offset before the hunk is stored as a negative number,
                // but a short field needs its whole range for large hunks
                offset: match (site.kind, site.width) {
                    (RelocationKind::PcRelative, _) | (_, 4) => signed,
                    _ => i64::from(value),
                },
                relocated: true,
            }),
        }
    }

    /// Every relocated offset from `start` on, in order.
    pub fn offsets_from(&self, start: u32) -> impl Iterator<Item = u32> + '_ {
        self.sites.range(start..).map(|(&offset, _)| offset)
    }

    /// The first relocated offset after `offset`.
    pub fn next_after(&self, offset: u32) -> Option<u32> {
        self.sites.range(offset + 1..).next().map(|(&site, _)| site)
    }

    /// Whether any of the `len` bytes at `offset` is relocated. The offset can
    /// be far outside the hunk.
    pub fn overlap(&self, offset: u32, len: u32) -> bool {
        let first = offset.saturating_sub(3);
        let mut near = self.sites.range(first..offset.saturating_add(len));
        near.any(|(&at, site)| at + site.width > offset)
    }

    /// Whether an operand is relocated to hold a whole address, and not a part
    /// of one or a distance.
    pub fn is_address(&self, inst: &Instruction, index: usize) -> bool {
        self.operand_site(inst, index).is_some_and(Site::is_address)
    }

    /// Whether an operand is relocated to hold a distance from the program's
    /// data pointer.
    pub fn is_data_relative(&self, inst: &Instruction, index: usize) -> bool {
        self.operand_site(inst, index)
            .is_some_and(|site| site.kind == RelocationKind::DataRelative)
    }

    /// Whether the number in an operand is relocated.
    pub fn is_relocated(&self, inst: &Instruction, index: usize) -> bool {
        self.operand_site(inst, index).is_some()
    }

    fn operand_site(&self, inst: &Instruction, index: usize) -> Option<Site> {
        self.get(operand_field(inst, index, OperandPart::Main)?.at)
    }

    /// Whether any part of an instruction is relocated.
    pub fn touch(&self, inst: &Instruction) -> bool {
        self.sites_in(inst).next().is_some()
    }

    /// Whether every relocation in an instruction falls on a field of the same
    /// size in one of its operands. If not, the bytes are data that happen to
    /// decode.
    pub fn fit(&self, inst: &Instruction) -> bool {
        self.sites_in(inst).all(|(at, site)| {
            (0..inst.operands.len())
                .flat_map(|index| OperandPart::ALL.map(|part| (index, part)))
                .filter_map(|(index, part)| operand_field(inst, index, part))
                .any(|field| field.at == at && field.width == site.width)
        })
    }

    fn sites_in(&self, inst: &Instruction) -> impl Iterator<Item = (u32, Site)> + '_ {
        let end = inst.address + u32::from(inst.size_bytes);
        let sites = self.sites.range(inst.address..end);
        sites.map(|(&at, &site)| (at, site))
    }
}

/// The big-endian longword at `offset`. Memory that is not stored is zero.
pub(crate) fn read_long(data: &[u8], offset: u32) -> u32 {
    read_field(data, offset, 4)
}

/// The big-endian number of `width` bytes at `offset`.
fn read_field(data: &[u8], offset: u32, width: u32) -> u32 {
    (0..width as usize).fold(0, |value, i| {
        value << 8 | u32::from(data.get(offset as usize + i).copied().unwrap_or(0))
    })
}

/// What the field at `offset` refers to, if it is relocated.
pub(crate) fn read_target<'a>(
    data: &[u8],
    offset: u32,
    relocations: &'a Relocations,
) -> Option<Target<'a>> {
    let site = relocations.get(offset)?;
    Some(relocations.target(site, read_field(data, offset, site.width)))
}

/// The location that the field at `offset` refers to, if it is relocated.
pub(crate) fn read_pointer(
    data: &[u8],
    offset: u32,
    relocations: &Relocations,
) -> Option<Reference> {
    read_target(data, offset, relocations)?.location()
}

/// The location that part of an operand refers to. See [`operand_target`].
pub(crate) fn operand_reference(
    inst: &Instruction,
    index: usize,
    part: OperandPart,
    hunk: usize,
    relocations: &Relocations,
) -> Option<Reference> {
    operand_target(inst, index, part, hunk, relocations)?.location()
}

/// What part of operand `index` of an instruction in hunk `hunk` refers to.
///
/// An absolute address counts only if it is relocated. Without a relocation it
/// is a fixed location such as a hardware register.
pub(crate) fn operand_target<'a>(
    inst: &Instruction,
    index: usize,
    part: OperandPart,
    hunk: usize,
    relocations: &'a Relocations,
) -> Option<Target<'a>> {
    let local = match part {
        OperandPart::Main => pc_displacement(inst, index),
        OperandPart::Outer => None,
    };

    if let Some(field) = operand_field(inst, index, part) {
        let site = relocations.get(field.at);
        if let Some(site) = site.filter(|site| site.width == field.width) {
            let target = relocations.target(site, field.value);
            return match (local, site.kind) {
                // The CPU adds the PC, but the loader subtracted the address
                // of the field, which can be further on
                (Some((pc, _)), RelocationKind::PcRelative) => {
                    Some(target.moved(pc - i64::from(field.at)))
                }
                (None, RelocationKind::Absolute | RelocationKind::DataRelative) => Some(target),
                // Such an operand cannot use a distance from itself. The symbol
                // is a number, and the type only says that the field is short
                (None, RelocationKind::PcRelative)
                    if site.width < 4 && matches!(site.base, SiteBase::External(_)) =>
                {
                    Some(target)
                }
                // The operand does not form an address in a known hunk
                _ => None,
            };
        }
    }

    let (pc, displacement) = local?;
    Some(Target::Location(Reference {
        hunk,
        offset: pc + displacement,
        relocated: false,
    }))
}

/// The PC and displacement that a PC-relative operand adds together.
fn pc_displacement(inst: &Instruction, index: usize) -> Option<(i64, i64)> {
    let branch_base = i64::from(inst.branch_base());
    let ea = match inst.operands.get(index)? {
        Operand::Displacement8(d) => return Some((branch_base, i64::from(*d))),
        Operand::Displacement16(d) => return Some((branch_base, i64::from(*d))),
        Operand::Displacement32(d) => return Some((branch_base, i64::from(*d))),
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

/// A number in an instruction that can depend on an address.
struct Field {
    /// Offset in the hunk.
    at: u32,
    /// Size in bytes.
    width: u32,
    /// The bytes as an unsigned number.
    value: u32,
}

/// The field that holds part of an operand. `None` if that part is not a field
/// of its own, such as the number in `addq`.
fn operand_field(inst: &Instruction, index: usize, part: OperandPart) -> Option<Field> {
    let (at, width) = field_place(inst, index, part)?;
    let start = at - inst.address;
    let end = start + width;
    (end <= u32::from(inst.size_bytes)).then(|| Field {
        at,
        width,
        value: read_field(&inst.raw_bytes, start, width),
    })
}

/// The hunk offset and size of the field that holds part of an operand.
fn field_place(inst: &Instruction, index: usize, part: OperandPart) -> Option<(u32, u32)> {
    let operand = inst.operands.get(index)?;
    let is_main = part == OperandPart::Main;
    let ea = match operand {
        Operand::Displacement8(_) | Operand::MoveqImmediate(_) => {
            return is_main.then_some((inst.address + 1, 1));
        }
        Operand::Displacement16(_) => return is_main.then(|| (inst.branch_base(), 2)),
        Operand::Displacement32(_) => return is_main.then(|| (inst.branch_base(), 4)),
        Operand::Ea(ea) => ea,
        _ => return None,
    };
    let extension = (*inst.extension_offsets.get(index)?)?;
    let at = inst.address + u32::from(extension);

    match ea {
        EffectiveAddress::AbsoluteLong(_) => return is_main.then_some((at, 4)),
        EffectiveAddress::AbsoluteShort(_)
        | EffectiveAddress::AddressDisplacement(..)
        | EffectiveAddress::PcDisplacement(_) => return is_main.then_some((at, 2)),
        // The low byte of the extension word
        EffectiveAddress::AddressIndex { .. } | EffectiveAddress::PcIndex { .. } => {
            return is_main.then_some((at + 1, 1));
        }
        EffectiveAddress::Immediate(_) => {
            let is_byte = matches!(
                inst.mnemonic,
                Mnemonic::Btst | Mnemonic::Bchg | Mnemonic::Bclr | Mnemonic::Bset | Mnemonic::Callm
            );
            return is_main.then_some(match inst.size {
                Some(Size::Long) => (at, 4),
                Some(Size::Byte) => (at + 1, 1),
                None if is_byte => (at + 1, 1),
                _ => (at, 2),
            });
        }
        EffectiveAddress::AddressBaseDisplacement { .. }
        | EffectiveAddress::PcBaseDisplacement { .. }
        | EffectiveAddress::AddressMemoryIndirectPost { .. }
        | EffectiveAddress::AddressMemoryIndirectPre { .. }
        | EffectiveAddress::PcMemoryIndirectPost { .. }
        | EffectiveAddress::PcMemoryIndirectPre { .. } => {}
        _ => return None,
    }

    // In the full extension word, bits 5-4 give the size of the base
    // displacement and bits 1-0 that of the outer one: 2 is word, 3 is long
    let format = inst.raw_bytes.get(usize::from(extension) + 1)?;
    let size = |bits: u8| match bits & 3 {
        2 => 2,
        3 => 4,
        _ => 0,
    };
    let base = size(format >> 4);
    let (at, width) = match part {
        OperandPart::Main => (at + 2, base),
        OperandPart::Outer => (at + 2 + base, size(*format)),
    };
    (width > 0).then_some((at, width))
}
