//! Decodes MMU and cache instructions.
//!
//! There are three sets. The 68851 is a coprocessor for the 68020, and the
//! 68030 contains part of it. The 68040 and 68060 have a simpler MMU with
//! instructions of its own.

use super::addressing::{EaClass, EffectiveAddress};
use super::decode::{read_immediate, DecodeCtx, DecodeError};
use super::fpu::{decode_conditional, read_displacement, read_wide};
use super::instruction::*;
use super::variants::{CpuSet, CpuVariant};

const ONLY_68020: CpuSet = CpuSet::only(CpuVariant::M68020);
const ONLY_68030: CpuSet = CpuSet::only(CpuVariant::M68030);
const ONLY_68040: CpuSet = CpuSet::only(CpuVariant::M68040);
const ONLY_68060: CpuSet = CpuSet::only(CpuVariant::M68060);

/// Registers accessed with PMOVE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmuRegister {
    /// Translation control
    Tc,
    /// DMA root pointer (68851)
    Drp,
    /// Supervisor root pointer
    Srp,
    /// CPU root pointer
    Crp,
    /// Current access level (68851)
    Cal,
    /// Validate access level (68851)
    Val,
    /// Stack change control (68851)
    Scc,
    /// Access control (68851)
    Ac,
    /// Status (68851)
    Psr,
    /// Cache status (68851)
    Pcsr,
    /// Breakpoint acknowledge data (68851)
    Bad(u8),
    /// Breakpoint acknowledge control (68851)
    Bac(u8),
    /// Status (68030). The 68851 calls it PSR.
    Mmusr,
    /// Transparent translation (68030)
    Tt0,
    Tt1,
}

impl MmuRegister {
    pub fn name(&self) -> String {
        let name = match self {
            MmuRegister::Tc => "tc",
            MmuRegister::Drp => "drp",
            MmuRegister::Srp => "srp",
            MmuRegister::Crp => "crp",
            MmuRegister::Cal => "cal",
            MmuRegister::Val => "val",
            MmuRegister::Scc => "scc",
            MmuRegister::Ac => "ac",
            MmuRegister::Psr => "psr",
            MmuRegister::Pcsr => "pcsr",
            MmuRegister::Mmusr => "mmusr",
            MmuRegister::Tt0 => "tt0",
            MmuRegister::Tt1 => "tt1",
            MmuRegister::Bad(number) => return format!("bad{number}"),
            MmuRegister::Bac(number) => return format!("bac{number}"),
        };
        name.to_string()
    }

    fn size(&self) -> Size {
        match self {
            MmuRegister::Tc | MmuRegister::Tt0 | MmuRegister::Tt1 => Size::Long,
            MmuRegister::Drp | MmuRegister::Srp | MmuRegister::Crp => Size::Double,
            MmuRegister::Cal | MmuRegister::Val | MmuRegister::Scc => Size::Byte,
            _ => Size::Word,
        }
    }
}

/// One of the 68851's 16 conditions: a bit of PSR, set or clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmuCondition(u8);

impl MmuCondition {
    fn from_bits(bits: u16) -> Option<Self> {
        (bits < 16).then_some(MmuCondition(bits as u8))
    }

    pub fn suffix(&self) -> &'static str {
        const NAMES: [&str; 16] = [
            "bs", "bc", "ls", "lc", "ss", "sc", "as", "ac", "ws", "wc", "is", "ic", "gs", "gc",
            "cs", "cc",
        ];
        NAMES[usize::from(self.0)]
    }
}

/// The caches that CINV and CPUSH work on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caches {
    /// Neither. This is a legal way to do nothing.
    None,
    Data,
    Instruction,
    Both,
}

impl Caches {
    pub fn name(&self) -> &'static str {
        match self {
            Caches::None => "nc",
            Caches::Data => "dc",
            Caches::Instruction => "ic",
            Caches::Both => "bc",
        }
    }
}

type Decoded = Result<Option<Instruction>, DecodeError>;

/// Decode an instruction for coprocessor 0: the 68851, or the MMU of the
/// 68030. `None` if it is not one.
pub(super) fn decode_mmu(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Decoded {
    let is_68020 = ctx.cpu == CpuVariant::M68020;
    // Do not read past the opcode for other CPUs
    if !is_68020 && ctx.cpu != CpuVariant::M68030 {
        return Ok(None);
    }
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let one_operand = |ctx: &mut DecodeCtx<'_>, mnemonic, allowed| {
        let ea = ctx.decode_ea(mode, reg, Size::Long, allowed)?;
        let operands = vec![Operand::Ea(ea)];
        Ok(Some(
            ctx.make_inst(mnemonic, None, None, operands, ONLY_68020),
        ))
    };
    match (opcode >> 6) & 0x7 {
        0 => decode_general(ctx, mode, reg),
        1 if is_68020 => decode_conditional(
            ctx,
            mode,
            reg,
            [Mnemonic::Pdbcc, Mnemonic::Ptrapcc, Mnemonic::Pscc],
            |bits| MmuCondition::from_bits(bits).map(Condition::Mmu),
            ONLY_68020,
        ),
        kind @ (2 | 3) if is_68020 => {
            let Some(condition) = MmuCondition::from_bits(opcode & 0x3F) else {
                return Ok(None);
            };
            let displacement = read_displacement(ctx, kind == 3)?;
            Ok(Some(ctx.make_inst(
                Mnemonic::Pbcc,
                Some(if kind == 3 { Size::Long } else { Size::Word }),
                Some(Condition::Mmu(condition)),
                vec![displacement],
                ONLY_68020,
            )))
        }
        4 if is_68020 => {
            let allowed = EaClass::CONTROL_ALTERABLE.or(EaClass::PREDECREMENT);
            one_operand(ctx, Mnemonic::Psave, allowed)
        }
        5 if is_68020 => {
            let allowed = EaClass::CONTROL.or(EaClass::POSTINCREMENT);
            one_operand(ctx, Mnemonic::Prestore, allowed)
        }
        _ => Ok(None),
    }
}

/// Decode everything whose second word says what to do.
fn decode_general(ctx: &mut DecodeCtx<'_>, mode: u8, reg: u8) -> Decoded {
    let ext = ctx.read_u16()?;
    let number = (ext >> 10) & 0x7;
    match ext >> 13 {
        0 | 2 | 3 => decode_pmove(ctx, ext, mode, reg),
        1 if number == 0 && ext & 0x01E0 == 0 => {
            let Some((function, cpus)) = function_code(ext) else {
                return Ok(None);
            };
            let mnemonic = if ext & 0x0200 != 0 {
                Mnemonic::Ploadr
            } else {
                Mnemonic::Ploadw
            };
            let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL_ALTERABLE)?;
            let operands = vec![function, Operand::Ea(ea)];
            Ok(Some(ctx.make_inst(mnemonic, None, None, operands, cpus)))
        }
        1 if number == 2 || number == 3 => {
            // The register is in the lowest bits
            if ext & 0x03F8 != 0 || (number == 2 && ext & 0x7 != 0) {
                return Ok(None);
            }
            let register = if number == 2 {
                Operand::MmuRegister(MmuRegister::Val)
            } else {
                Operand::Ea(EffectiveAddress::AddressDirect((ext & 0x7) as u8))
            };
            let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL_ALTERABLE)?;
            Ok(Some(ctx.make_inst(
                Mnemonic::Pvalid,
                Some(Size::Long),
                None,
                vec![register, Operand::Ea(ea)],
                ONLY_68020,
            )))
        }
        1 => decode_pflush(ctx, ext, mode, reg),
        4 => decode_ptest(ctx, ext, mode, reg),
        5 if ext == 0xA000 => {
            let operand = if (mode, reg) == (7, 4) {
                read_wide(ctx, Size::Double)?
            } else {
                let allowed = EaClass::DATA.without(EaClass::DATA_REGISTER);
                Operand::Ea(ctx.decode_ea(mode, reg, Size::Double, allowed)?)
            };
            Ok(Some(ctx.make_inst(
                Mnemonic::Pflushr,
                Some(Size::Double),
                None,
                vec![operand],
                ONLY_68020,
            )))
        }
        _ => Ok(None),
    }
}

/// PMOVE: the top six bits of the second word name the register, bit 9 is set
/// to read it, and bit 8 leaves the address translation cache alone (68030).
fn decode_pmove(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let either = ONLY_68020.or(ONLY_68030);
    let number = ((ext >> 2) & 0x7) as u8;
    let (register, cpus) = match ext >> 10 {
        0b000_010 => (MmuRegister::Tt0, ONLY_68030),
        0b000_011 => (MmuRegister::Tt1, ONLY_68030),
        0b010_000 => (MmuRegister::Tc, either),
        0b010_001 => (MmuRegister::Drp, ONLY_68020),
        0b010_010 => (MmuRegister::Srp, either),
        0b010_011 => (MmuRegister::Crp, either),
        0b010_100 => (MmuRegister::Cal, ONLY_68020),
        0b010_101 => (MmuRegister::Val, ONLY_68020),
        0b010_110 => (MmuRegister::Scc, ONLY_68020),
        0b010_111 => (MmuRegister::Ac, ONLY_68020),
        0b011_000 if ctx.cpu == CpuVariant::M68030 => (MmuRegister::Mmusr, ONLY_68030),
        0b011_000 => (MmuRegister::Psr, ONLY_68020),
        0b011_001 => (MmuRegister::Pcsr, ONLY_68020),
        0b011_100 => (MmuRegister::Bad(number), ONLY_68020),
        0b011_101 => (MmuRegister::Bac(number), ONLY_68020),
        _ => return Ok(None),
    };
    let reads = ext & 0x0200 != 0;
    let keeps_cache = ext & 0x0100 != 0;
    let numbered = matches!(register, MmuRegister::Bad(_) | MmuRegister::Bac(_));
    let unused = if numbered { 0x00E3 } else { 0x00FF };
    let is_status = matches!(
        register,
        MmuRegister::Mmusr | MmuRegister::Psr | MmuRegister::Pcsr
    );
    if ext & unused != 0
        // The status registers have nothing to do with the cache
        || (keeps_cache && (reads || is_status))
        || (register == MmuRegister::Pcsr && !reads)
    {
        return Ok(None);
    }
    let cpus = if keeps_cache {
        cpus.and(ONLY_68030)
    } else {
        cpus
    };

    let size = register.size();
    let is_double = size == Size::Double;
    // The 68030 takes only these. The 68851 takes any operand that fits
    let on_both = EaClass::CONTROL_ALTERABLE;
    let on_68851 = match (reads, is_double) {
        (true, true) => EaClass::MEMORY_ALTERABLE,
        (true, false) => EaClass::ALTERABLE,
        (false, true) => EaClass::DATA.without(EaClass::DATA_REGISTER),
        (false, false) => EaClass::ANY,
    };
    let cpus = cpus.and(if on_both.contains(mode, reg) {
        either
    } else {
        ONLY_68020.when(on_68851.contains(mode, reg))
    });
    if !cpus.contains(ctx.cpu) {
        return Ok(None);
    }
    // Address registers have no bytes
    if size == Size::Byte && mode == 1 {
        return Ok(None);
    }
    let operand = if (mode, reg) == (7, 4) && is_double {
        read_wide(ctx, size)?
    } else {
        Operand::Ea(ctx.decode_ea(mode, reg, size, EaClass::ANY)?)
    };
    let register = Operand::MmuRegister(register);
    let operands = if reads {
        vec![register, operand]
    } else {
        vec![operand, register]
    };
    let mnemonic = if keeps_cache {
        Mnemonic::Pmovefd
    } else {
        Mnemonic::Pmove
    };
    Ok(Some(ctx.make_inst(
        mnemonic,
        Some(size),
        None,
        operands,
        cpus,
    )))
}

/// PFLUSHA, PFLUSH and PFLUSHS. The operand is only read from the opcode if
/// the instruction uses it.
fn decode_pflush(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let either = ONLY_68020.or(ONLY_68030);
    let kind = (ext >> 10) & 0x7;
    let has_ea = (mode, reg) != (0, 0);
    if kind == 1 {
        let valid = ext == 0x2400 && !has_ea;
        return Ok(valid.then(|| ctx.make_inst(Mnemonic::Pflusha, None, None, vec![], either)));
    }
    let (mnemonic, with_ea, cpus) = match kind {
        4 => (Mnemonic::Pflush, false, either),
        5 => (Mnemonic::Pflushs, false, ONLY_68020),
        6 => (Mnemonic::Pflush, true, either),
        7 => (Mnemonic::Pflushs, true, ONLY_68020),
        _ => return Ok(None),
    };
    let Some((function, function_cpus)) = function_code(ext) else {
        return Ok(None);
    };
    // The mask has four bits on the 68851, and three on the 68030
    let mask = (ext >> 5) & 0xF;
    let cpus = cpus.and(function_cpus);
    let cpus = if mask > 7 { cpus.and(ONLY_68020) } else { cpus };
    if ext & 0x0200 != 0 || (!with_ea && has_ea) {
        return Ok(None);
    }
    let mut operands = vec![function, Operand::QuickImmediate(mask as u8)];
    if with_ea {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL_ALTERABLE)?;
        operands.push(Operand::Ea(ea));
    }
    Ok(Some(ctx.make_inst(mnemonic, None, None, operands, cpus)))
}

/// PTESTR and PTESTW of the 68851 and 68030.
fn decode_ptest(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let Some((function, cpus)) = function_code(ext) else {
        return Ok(None);
    };
    let level = ((ext >> 10) & 0x7) as u8;
    let has_register = ext & 0x0100 != 0;
    let register = ((ext >> 5) & 0x7) as u8;
    // Level 0 only searches the cache, so there is no descriptor to point to
    if (has_register && level == 0) || (!has_register && register != 0) {
        return Ok(None);
    }
    let mnemonic = if ext & 0x0200 != 0 {
        Mnemonic::Ptestr
    } else {
        Mnemonic::Ptestw
    };
    let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL_ALTERABLE)?;
    let mut operands = vec![function, Operand::Ea(ea), Operand::QuickImmediate(level)];
    if has_register {
        operands.push(Operand::Ea(EffectiveAddress::AddressDirect(register)));
    }
    Ok(Some(ctx.make_inst(mnemonic, None, None, operands, cpus)))
}

/// The function code in the low five bits of the second word: a number, a data
/// register, SFC or DFC. The 68851 has four-bit codes, and the 68030 three.
fn function_code(ext: u16) -> Option<(Operand, CpuSet)> {
    let either = ONLY_68020.or(ONLY_68030);
    let low = (ext & 0x7) as u8;
    Some(match ext & 0x1F {
        0 => (Operand::ControlRegister(ControlRegister::Sfc), either),
        1 => (Operand::ControlRegister(ControlRegister::Dfc), either),
        0x08..=0x0F => (Operand::Ea(EffectiveAddress::DataDirect(low)), either),
        0x10..=0x17 => (Operand::QuickImmediate(low), either),
        0x18..=0x1F => (Operand::QuickImmediate(low + 8), ONLY_68020),
        _ => return None,
    })
}

/// Decode the line-F instructions of the 68040 and 68060 that belong to no
/// coprocessor. `None` if it is not one.
pub(super) fn decode_later(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Decoded {
    let both = ONLY_68040.or(ONLY_68060);
    if !both.contains(ctx.cpu) {
        return Ok(None);
    }
    let number = (opcode & 0x7) as u8;
    let indirect = || Operand::Ea(EffectiveAddress::AddressIndirect(number));
    let kind = (opcode >> 3) & 0x3;
    let (mnemonic, operands, cpus) = match opcode {
        0xF400..=0xF4FF => {
            let mnemonic = match (opcode & 0x20 != 0, kind) {
                (false, 1) => Mnemonic::Cinvl,
                (false, 2) => Mnemonic::Cinvp,
                (false, 3) => Mnemonic::Cinva,
                (true, 1) => Mnemonic::Cpushl,
                (true, 2) => Mnemonic::Cpushp,
                (true, 3) => Mnemonic::Cpusha,
                _ => return Ok(None),
            };
            let caches = Operand::Caches(match (opcode >> 6) & 0x3 {
                0 => Caches::None,
                1 => Caches::Data,
                2 => Caches::Instruction,
                _ => Caches::Both,
            });
            // The whole cache needs no address, whatever the register field
            let operands = match kind {
                3 => vec![caches],
                _ => vec![caches, indirect()],
            };
            (mnemonic, operands, both)
        }
        0xF500..=0xF507 => (Mnemonic::Pflushn, vec![indirect()], both),
        0xF508..=0xF50F => (Mnemonic::Pflush, vec![indirect()], both),
        0xF510..=0xF517 => (Mnemonic::Pflushan, vec![], both),
        0xF518..=0xF51F => (Mnemonic::Pflusha, vec![], both),
        0xF548..=0xF54F => (Mnemonic::Ptestw, vec![indirect()], ONLY_68040),
        0xF568..=0xF56F => (Mnemonic::Ptestr, vec![indirect()], ONLY_68040),
        0xF588..=0xF58F => (Mnemonic::Plpaw, vec![indirect()], ONLY_68060),
        0xF5C8..=0xF5CF => (Mnemonic::Plpar, vec![indirect()], ONLY_68060),
        0xF600..=0xF61F => {
            let register = if kind < 2 {
                Operand::Ea(EffectiveAddress::AddressPostIncrement(number))
            } else {
                indirect()
            };
            let absolute = Operand::Ea(ctx.decode_ea(7, 1, Size::Long, EaClass::ANY)?);
            let operands = if kind & 1 == 0 {
                vec![register, absolute]
            } else {
                vec![absolute, register]
            };
            (Mnemonic::Move16, operands, both)
        }
        0xF620..=0xF627 => {
            let ext = ctx.read_u16()?;
            if ext & 0x8FFF != 0x8000 {
                return Ok(None);
            }
            let destination = ((ext >> 12) & 0x7) as u8;
            let operands = [number, destination]
                .map(|n| Operand::Ea(EffectiveAddress::AddressPostIncrement(n)));
            (Mnemonic::Move16, operands.to_vec(), both)
        }
        0xF800 => {
            if ctx.read_u16()? != 0x01C0 {
                return Ok(None);
            }
            let status = EffectiveAddress::Immediate(read_immediate(ctx, Size::Word)?);
            (Mnemonic::Lpstop, vec![Operand::Ea(status)], ONLY_68060)
        }
        _ => return Ok(None),
    };
    Ok(Some(ctx.make_inst(mnemonic, None, None, operands, cpus)))
}
