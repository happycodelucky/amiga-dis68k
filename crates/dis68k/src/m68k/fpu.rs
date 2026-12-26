//! Decodes FPU instructions: those of the 68881 and 68882 coprocessors, and
//! those that the 68040 and 68060 added.
//!
//! The 68040 and 68060 leave many of the older ones to software
//! (`68040.library` and `68060.library` on the Amiga). Programs can still use
//! them, so they count as present.

use super::addressing::{EaClass, EffectiveAddress};
use super::decode::{read_immediate, DecodeCtx, DecodeError};
use super::instruction::*;
use super::variants::{CpuSet, CpuVariant};

/// Defines the operations with their names and their 7-bit numbers.
macro_rules! float_operations {
    ($($variant:ident = $bits:literal $name:literal,)*) => {
        /// What an FPU instruction calculates.
        ///
        /// `Fs` and `Fd` in a name mean that the result is rounded to single or
        /// double precision (68040+). `Fsgl` is the older way to get single
        /// precision, and also loses precision in the operands.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum FloatOperation {
            $($variant,)*
        }

        impl FloatOperation {
            fn from_bits(bits: u16) -> Option<Self> {
                match bits {
                    $($bits => Some(FloatOperation::$variant),)*
                    _ => None,
                }
            }

            pub fn name(&self) -> &'static str {
                match self {
                    $(FloatOperation::$variant => $name,)*
                }
            }
        }
    };
}

float_operations! {
    Fmove = 0x00 "fmove",
    Fint = 0x01 "fint",
    Fsinh = 0x02 "fsinh",
    Fintrz = 0x03 "fintrz",
    Fsqrt = 0x04 "fsqrt",
    Flognp1 = 0x06 "flognp1",
    Fetoxm1 = 0x08 "fetoxm1",
    Ftanh = 0x09 "ftanh",
    Fatan = 0x0A "fatan",
    Fasin = 0x0C "fasin",
    Fatanh = 0x0D "fatanh",
    Fsin = 0x0E "fsin",
    Ftan = 0x0F "ftan",
    Fetox = 0x10 "fetox",
    Ftwotox = 0x11 "ftwotox",
    Ftentox = 0x12 "ftentox",
    Flogn = 0x14 "flogn",
    Flog10 = 0x15 "flog10",
    Flog2 = 0x16 "flog2",
    Fabs = 0x18 "fabs",
    Fcosh = 0x19 "fcosh",
    Fneg = 0x1A "fneg",
    Facos = 0x1C "facos",
    Fcos = 0x1D "fcos",
    Fgetexp = 0x1E "fgetexp",
    Fgetman = 0x1F "fgetman",
    Fdiv = 0x20 "fdiv",
    Fmod = 0x21 "fmod",
    Fadd = 0x22 "fadd",
    Fmul = 0x23 "fmul",
    Fsgldiv = 0x24 "fsgldiv",
    Frem = 0x25 "frem",
    Fscale = 0x26 "fscale",
    Fsglmul = 0x27 "fsglmul",
    Fsub = 0x28 "fsub",
    // The low three bits are the register for the cosine
    Fsincos = 0x30 "fsincos",
    Fcmp = 0x38 "fcmp",
    Ftst = 0x3A "ftst",
    Fsmove = 0x40 "fsmove",
    Fssqrt = 0x41 "fssqrt",
    Fdmove = 0x44 "fdmove",
    Fdsqrt = 0x45 "fdsqrt",
    Fsabs = 0x58 "fsabs",
    Fsneg = 0x5A "fsneg",
    Fdabs = 0x5C "fdabs",
    Fdneg = 0x5E "fdneg",
    Fsdiv = 0x60 "fsdiv",
    Fsadd = 0x62 "fsadd",
    Fsmul = 0x63 "fsmul",
    Fddiv = 0x64 "fddiv",
    Fdadd = 0x66 "fdadd",
    Fdmul = 0x67 "fdmul",
    Fssub = 0x68 "fssub",
    Fdsub = 0x6C "fdsub",
}

impl FloatOperation {
    /// Whether the destination is only written. If one register is both
    /// source and destination, these are written with one operand.
    fn is_monadic(&self) -> bool {
        use FloatOperation::*;
        !matches!(
            self,
            Fmove
                | Fsmove
                | Fdmove
                | Fdiv
                | Fmod
                | Fadd
                | Fmul
                | Fsgldiv
                | Frem
                | Fscale
                | Fsglmul
                | Fsub
                | Fsincos
                | Fcmp
                | Ftst
                | Fsdiv
                | Fsadd
                | Fsmul
                | Fddiv
                | Fdadd
                | Fdmul
                | Fssub
                | Fdsub
        )
    }
}

/// One of the FPU's 32 conditions. The second half are the same as the first,
/// but cause an exception if an operand is not a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloatCondition(u8);

impl FloatCondition {
    fn from_bits(bits: u16) -> Option<Self> {
        (bits < 32).then_some(FloatCondition(bits as u8))
    }

    pub fn suffix(&self) -> &'static str {
        const NAMES: [&str; 32] = [
            "f", "eq", "ogt", "oge", "olt", "ole", "ogl", "or", "un", "ueq", "ugt", "uge", "ult",
            "ule", "ne", "t", "sf", "seq", "gt", "ge", "lt", "le", "gl", "gle", "ngle", "ngl",
            "nle", "nlt", "nge", "ngt", "sne", "st",
        ];
        NAMES[usize::from(self.0)]
    }

    /// The condition holds whatever the operands were.
    pub(crate) fn is_always(&self) -> bool {
        self.0 & 0xF == 0xF
    }
}

/// A set of the FPU's control registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloatControlRegisters(u8);

impl FloatControlRegisters {
    /// The names of the registers, in the order that they have in memory.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let set = self.0;
        [(4, "fpcr"), (2, "fpsr"), (1, "fpiar")]
            .into_iter()
            .filter(move |(bit, _)| set & bit != 0)
            .map(|(_, name)| name)
    }

    pub fn count(&self) -> u32 {
        self.0.count_ones()
    }
}

/// The value of an entry in the FPU's table of constants, as text.
pub(crate) fn constant_name(offset: u8) -> Option<&'static str> {
    Some(match offset {
        0x00 => "pi",
        0x0B => "log10(2)",
        0x0C => "e",
        0x0D => "log2(e)",
        0x0E => "log10(e)",
        0x0F => "0.0",
        0x30 => "ln(2)",
        0x31 => "ln(10)",
        0x32 => "1.0",
        0x33 => "10.0",
        0x34 => "1e2",
        0x35 => "1e4",
        0x36 => "1e8",
        0x37 => "1e16",
        0x38 => "1e32",
        0x39 => "1e64",
        0x3A => "1e128",
        0x3B => "1e256",
        0x3C => "1e512",
        0x3D => "1e1024",
        0x3E => "1e2048",
        0x3F => "1e4096",
        _ => return None,
    })
}

/// The value of a floating-point immediate, as text. `None` if it is packed
/// decimal, or too large or small to work out.
pub(crate) fn value_text(bits: u128, size: Size) -> Option<String> {
    let value = match size {
        // Shown as a single, `0.1` stays `0.1`
        Size::Single => return Some(format!("{:?}", f32::from_bits(bits as u32))),
        Size::Double => f64::from_bits(bits as u64),
        Size::Extended => {
            // Sign, 15-bit exponent, 16 unused bits and 64-bit mantissa with
            // its integer bit
            let exponent = (bits >> 80) as i32 & 0x7FFF;
            let mantissa = bits as u64;
            let magnitude = match (exponent, mantissa << 1) {
                (0x7FFF, 0) => f64::INFINITY,
                (0x7FFF, _) => f64::NAN,
                _ if mantissa == 0 => 0.0,
                _ => mantissa as f64 * 2f64.powi(exponent - 16383 - 63),
            };
            if (magnitude == 0.0 && mantissa != 0)
                || (magnitude.is_infinite() && exponent != 0x7FFF)
            {
                return None;
            }
            if bits >> 95 & 1 != 0 {
                -magnitude
            } else {
                magnitude
            }
        }
        _ => return None,
    };
    Some(format!("{value:?}"))
}

type Decoded = Result<Option<Instruction>, DecodeError>;

/// Decode an instruction for coprocessor 1. `None` if it is not one.
pub(super) fn decode_fpu(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Decoded {
    // Do not read past the opcode for a CPU without an FPU
    if ctx.cpu < CpuVariant::M68020 {
        return Ok(None);
    }
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let all = CpuSet::from(CpuVariant::M68020);
    match (opcode >> 6) & 0x7 {
        0 => decode_general(ctx, mode, reg),
        1 => decode_conditional(
            ctx,
            mode,
            reg,
            [Mnemonic::Fdbcc, Mnemonic::Ftrapcc, Mnemonic::Fscc],
            |bits| FloatCondition::from_bits(bits).map(Condition::Float),
            all,
        ),
        kind @ (2 | 3) => {
            let Some(condition) = FloatCondition::from_bits(opcode & 0x3F) else {
                return Ok(None);
            };
            let displacement = read_displacement(ctx, kind == 3)?;
            // A branch that is never taken, to the next instruction
            if opcode == 0xF280 && displacement == Operand::Displacement16(0) {
                return Ok(Some(ctx.make_inst(Mnemonic::Fnop, None, None, vec![], all)));
            }
            Ok(Some(ctx.make_inst(
                Mnemonic::Fbcc,
                Some(if kind == 3 { Size::Long } else { Size::Word }),
                Some(Condition::Float(condition)),
                vec![displacement],
                all,
            )))
        }
        4 => {
            let allowed = EaClass::CONTROL_ALTERABLE.or(EaClass::PREDECREMENT);
            let ea = ctx.decode_ea(mode, reg, Size::Long, allowed)?;
            let operands = vec![Operand::Ea(ea)];
            Ok(Some(ctx.make_inst(
                Mnemonic::Fsave,
                None,
                None,
                operands,
                all,
            )))
        }
        5 => {
            let allowed = EaClass::CONTROL.or(EaClass::POSTINCREMENT);
            let ea = ctx.decode_ea(mode, reg, Size::Long, allowed)?;
            let operands = vec![Operand::Ea(ea)];
            Ok(Some(ctx.make_inst(
                Mnemonic::Frestore,
                None,
                None,
                operands,
                all,
            )))
        }
        _ => Ok(None),
    }
}

/// Decode an instruction with a condition in its second word: `xDBcc`,
/// `xTRAPcc` or `xScc`, in this order in `mnemonics`. The FPU and the 68851
/// have the same ones.
pub(super) fn decode_conditional(
    ctx: &mut DecodeCtx<'_>,
    mode: u8,
    reg: u8,
    mnemonics: [Mnemonic; 3],
    condition: impl Fn(u16) -> Option<Condition>,
    cpus: CpuSet,
) -> Decoded {
    let Some(condition) = condition(ctx.read_u16()?) else {
        return Ok(None);
    };
    let [dbcc, trapcc, scc] = mnemonics;
    let (mnemonic, size, operands) = match (mode, reg) {
        (1, _) => {
            let counter = Operand::Ea(EffectiveAddress::DataDirect(reg));
            let displacement = read_displacement(ctx, false)?;
            (dbcc, Some(Size::Word), vec![counter, displacement])
        }
        (7, 2 | 3) => {
            let size = if reg == 2 { Size::Word } else { Size::Long };
            let value = EffectiveAddress::Immediate(read_immediate(ctx, size)?);
            (trapcc, Some(size), vec![Operand::Ea(value)])
        }
        (7, 4) => (trapcc, None, vec![]),
        _ => {
            let ea = ctx.decode_ea(mode, reg, Size::Byte, EaClass::DATA_ALTERABLE)?;
            (scc, Some(Size::Byte), vec![Operand::Ea(ea)])
        }
    };
    let inst = ctx.make_inst(mnemonic, size, Some(condition), operands, cpus);
    Ok(Some(inst))
}

/// Read the displacement of a branch: 16 or 32 bits.
pub(super) fn read_displacement(
    ctx: &mut DecodeCtx<'_>,
    long: bool,
) -> Result<Operand, DecodeError> {
    Ok(if long {
        Operand::Displacement32(ctx.read_u32()? as i32)
    } else {
        Operand::Displacement16(ctx.read_u16()? as i16)
    })
}

/// Read an immediate that is wider than 32 bits, or a single.
pub(super) fn read_wide(ctx: &mut DecodeCtx<'_>, size: Size) -> Result<Operand, DecodeError> {
    let mut bits = 0;
    for _ in 0..size.bytes() / 4 {
        bits = bits << 32 | u128::from(ctx.read_u32()?);
    }
    Ok(Operand::WideImmediate(bits))
}

/// Decode everything whose second word says what to do.
fn decode_general(ctx: &mut DecodeCtx<'_>, mode: u8, reg: u8) -> Decoded {
    let ext = ctx.read_u16()?;
    let has_ea = (mode, reg) != (0, 0);
    let source = (ext >> 10) & 0x7;
    match ext >> 13 {
        // Between FPU registers
        0 if !has_ea => {
            let source = Operand::FloatRegister(source as u8);
            Ok(calculation(ctx, ext, Size::Extended, source))
        }
        2 if source == 7 && !has_ea => {
            let offset = Operand::QuickImmediate((ext & 0x7F) as u8);
            let operands = vec![offset, destination(ext)];
            Ok(Some(ctx.make_inst(
                Mnemonic::Fmovecr,
                Some(Size::Extended),
                None,
                operands,
                CpuVariant::M68020,
            )))
        }
        2 if source != 7 => {
            let size = format(source);
            let source = match (mode, reg) {
                (7, 4) if !matches!(size, Size::Byte | Size::Word | Size::Long) => {
                    read_wide(ctx, size)?
                }
                _ => Operand::Ea(ctx.decode_ea(
                    mode,
                    reg,
                    size,
                    in_memory_or(size, EaClass::DATA),
                )?),
            };
            Ok(calculation(ctx, ext, size, source))
        }
        3 => decode_store(ctx, ext, mode, reg),
        4 | 5 => decode_control(ctx, ext, mode, reg),
        6 | 7 => decode_fmovem(ctx, ext, mode, reg),
        _ => Ok(None),
    }
}

/// The format in bits 12-10 of the second word.
fn format(bits: u16) -> Size {
    match bits & 0x7 {
        0 => Size::Long,
        1 => Size::Single,
        2 => Size::Extended,
        4 => Size::Word,
        5 => Size::Double,
        6 => Size::Byte,
        // 3, and 7 when storing
        _ => Size::Packed,
    }
}

/// `modes`, but without Dn if the format does not fit in a data register.
fn in_memory_or(size: Size, modes: EaClass) -> EaClass {
    match size {
        Size::Byte | Size::Word | Size::Long | Size::Single => modes,
        _ => modes.without(EaClass::DATA_REGISTER),
    }
}

fn destination(ext: u16) -> Operand {
    Operand::FloatRegister(((ext >> 7) & 0x7) as u8)
}

fn calculation(ctx: &DecodeCtx<'_>, ext: u16, size: Size, source: Operand) -> Option<Instruction> {
    let number = ext & 0x7F;
    let is_sincos = number & 0x78 == 0x30;
    let operation = FloatOperation::from_bits(if is_sincos { 0x30 } else { number })?;
    let destination = destination(ext);
    let operands = match (operation, &destination) {
        // The destination field has no meaning here
        (FloatOperation::Ftst, _) => vec![source],
        (FloatOperation::Fsincos, Operand::FloatRegister(sine)) => {
            let cosine = (ext & 0x7) as u8;
            vec![source, Operand::FloatRegisterPair(cosine, *sine)]
        }
        _ if operation.is_monadic() && source == destination => vec![source],
        _ => vec![source, destination],
    };
    let first = if number >= 0x40 {
        CpuVariant::M68040
    } else {
        CpuVariant::M68020
    };
    Some(ctx.make_inst(
        Mnemonic::Float(operation),
        Some(size),
        None,
        operands,
        first,
    ))
}

/// FMOVE from an FPU register to memory or a data register.
fn decode_store(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let destination_format = (ext >> 10) & 0x7;
    let size = format(destination_format);
    let factor = ext & 0x7F;
    let factor = match destination_format {
        // A signed 7-bit number
        3 => Some(KFactor::Immediate(((factor as i8) << 1) >> 1)),
        7 if factor & 0xF == 0 => Some(KFactor::Register((factor >> 4) as u8)),
        _ if factor == 0 => None,
        _ => return Ok(None),
    };
    let allowed = in_memory_or(size, EaClass::DATA_ALTERABLE);
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    let mut operands = vec![destination(ext), Operand::Ea(ea)];
    operands.extend(factor.map(Operand::KFactor));
    Ok(Some(ctx.make_inst(
        Mnemonic::Float(FloatOperation::Fmove),
        Some(size),
        None,
        operands,
        CpuVariant::M68020,
    )))
}

/// FMOVE and FMOVEM with FPCR, FPSR and FPIAR.
fn decode_control(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let registers = FloatControlRegisters(((ext >> 10) & 0x7) as u8);
    if ext & 0x03FF != 0 || registers.count() == 0 {
        return Ok(None);
    }
    let to_memory = ext & 0x2000 != 0;
    let mut allowed = if to_memory {
        EaClass::MEMORY_ALTERABLE
    } else {
        EaClass::DATA.without(EaClass::DATA_REGISTER)
    };
    if registers.count() == 1 {
        allowed = allowed.or(EaClass::DATA_REGISTER);
    }
    // FPIAR holds an address, so an address register can hold it
    if registers.0 == 1 {
        allowed = allowed.or(EaClass::ADDRESS_REGISTER);
    }
    // Several registers need an immediate for each, which no assembler
    // syntax agrees on
    if (mode, reg) == (7, 4) && registers.count() > 1 {
        return Ok(None);
    }
    let ea = Operand::Ea(ctx.decode_ea(mode, reg, Size::Long, allowed)?);
    let registers_operand = Operand::FloatControl(registers);
    let operands = if to_memory {
        vec![registers_operand, ea]
    } else {
        vec![ea, registers_operand]
    };
    let mnemonic = if registers.count() == 1 {
        Mnemonic::FmoveControl
    } else {
        Mnemonic::Fmovem
    };
    let size = Some(Size::Long);
    Ok(Some(ctx.make_inst(
        mnemonic,
        size,
        None,
        operands,
        CpuVariant::M68020,
    )))
}

/// FMOVEM with FP0-FP7.
fn decode_fmovem(ctx: &mut DecodeCtx<'_>, ext: u16, mode: u8, reg: u8) -> Decoded {
    let to_memory = ext & 0x2000 != 0;
    // Bit 12 is clear for -(An), which reverses the list
    let reversed = ext & 0x1000 == 0;
    let in_register = ext & 0x0800 != 0;
    let field = (ext & 0xFF) as u8;
    let allowed = match (to_memory, reversed) {
        (true, true) => EaClass::PREDECREMENT,
        (true, false) => EaClass::CONTROL_ALTERABLE,
        (false, false) => EaClass::CONTROL.or(EaClass::POSTINCREMENT),
        (false, true) => return Ok(None),
    };
    if ext & 0x0700 != 0 || (in_register && field & 0x8F != 0) {
        return Ok(None);
    }
    let list = if in_register {
        Operand::FloatRegisterListIn(field >> 4)
    } else if reversed {
        Operand::FloatRegisterList(field)
    } else {
        Operand::FloatRegisterList(field.reverse_bits())
    };
    let ea = Operand::Ea(ctx.decode_ea(mode, reg, Size::Extended, allowed)?);
    let operands = if to_memory {
        vec![list, ea]
    } else {
        vec![ea, list]
    };
    Ok(Some(ctx.make_inst(
        Mnemonic::Fmovem,
        Some(Size::Extended),
        None,
        operands,
        CpuVariant::M68020,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        let text = |bits, size| value_text(bits, size).unwrap();
        assert_eq!(text(0x3DCC_CCCD, Size::Single), "0.1");
        assert_eq!(text(0xBFF8_0000_0000_0000, Size::Double), "-1.5");
        assert_eq!(text(0x7FF0_0000_0000_0000, Size::Double), "inf");
        // 1.5 and -2 with a 16383 bias and an explicit integer bit
        assert_eq!(text(0x3FFF_0000_C000_0000_0000_0000, Size::Extended), "1.5");
        assert_eq!(
            text(0xC000_0000_8000_0000_0000_0000, Size::Extended),
            "-2.0"
        );
        assert_eq!(text(0, Size::Extended), "0.0");
        assert_eq!(text(0x7FFF_0000_0000_0000_0000_0000, Size::Extended), "inf");
        // 2^16383 does not fit in a double
        assert_eq!(
            value_text(0x7FFE_0000_8000_0000_0000_0000, Size::Extended),
            None
        );
        assert_eq!(value_text(0, Size::Packed), None);
    }
}
