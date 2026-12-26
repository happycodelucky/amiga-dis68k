//! Which registers an instruction changes.

use super::addressing::{EffectiveAddress, IndexRegister};
use super::fpu::FloatOperation;
use super::instruction::{Instruction, Mnemonic, Operand};

/// The bit for a register in a set: D0-D7 are bits 0-7, A0-A7 bits 8-15.
pub(crate) fn register_bit(register: IndexRegister) -> u16 {
    match register {
        IndexRegister::Data(n) => 1 << n,
        IndexRegister::Address(n) => 1 << (8 + n),
    }
}

/// The registers that an instruction may change, as a set of bits.
///
/// This leaves out the use of the stack by calls, returns, `pea`, `link` and
/// `unlk`, and whatever the code reached by a call or trap does.
pub(crate) fn written_registers(inst: &Instruction) -> u16 {
    let stepped = |operand: &Operand| match *operand {
        Operand::Ea(
            EffectiveAddress::AddressPostIncrement(n) | EffectiveAddress::AddressPreDecrement(n),
        ) => register_bit(IndexRegister::Address(n)),
        _ => 0,
    };
    let operands = inst.operands.iter();
    result_registers(inst) | operands.fold(0, |set, operand| set | stepped(operand))
}

/// The registers that hold a result of an instruction. Address registers that
/// `(An)+` and `-(An)` step along are not included.
pub(crate) fn result_registers(inst: &Instruction) -> u16 {
    let direct = |operand: &Operand| match *operand {
        Operand::Ea(EffectiveAddress::DataDirect(n)) => register_bit(IndexRegister::Data(n)),
        Operand::Ea(EffectiveAddress::AddressDirect(n)) => register_bit(IndexRegister::Address(n)),
        Operand::DataRegisterPair(a, b) => 1 << a | 1 << b,
        _ => 0,
    };
    if only_reads(inst.mnemonic) {
        return 0;
    }
    match inst.mnemonic {
        Mnemonic::Movem => match inst.operands[..] {
            [Operand::Ea(_), Operand::RegisterList(mask)] => mask,
            _ => 0,
        },
        // The translated address replaces the one in An
        Mnemonic::Plpar | Mnemonic::Plpaw => match inst.operands[..] {
            [Operand::Ea(EffectiveAddress::AddressIndirect(n))] => {
                register_bit(IndexRegister::Address(n))
            }
            _ => 0,
        },
        // These write an operand other than the last, or more than one
        Mnemonic::Exg
        | Mnemonic::Link
        | Mnemonic::Dbcc
        | Mnemonic::Fdbcc
        | Mnemonic::Pdbcc
        | Mnemonic::Cas
        | Mnemonic::Cas2
        | Mnemonic::Pack
        | Mnemonic::Unpk
        | Mnemonic::Bfchg
        | Mnemonic::Bfclr
        | Mnemonic::Bfset
        | Mnemonic::Bfins => inst.operands.iter().fold(0, |set, op| set | direct(op)),
        _ => inst.operands.last().map_or(0, direct),
    }
}

/// The operand that an instruction stores its result in, if that is an
/// effective address.
pub(crate) fn written_operand(inst: &Instruction) -> Option<usize> {
    if only_reads(inst.mnemonic) {
        return None;
    }
    // These describe the operand before them
    let is_part = |op: &Operand| matches!(op, Operand::BitField { .. } | Operand::KFactor(_));
    let last = inst.operands.iter().rposition(|op| !is_part(op))?;
    matches!(inst.operands[last], Operand::Ea(_)).then_some(last)
}

/// Whether an instruction changes no general register and no memory, apart from
/// address registers that `(An)+` and `-(An)` step along.
pub(crate) fn only_reads(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Cmp
            | Mnemonic::Cmpa
            | Mnemonic::Cmpi
            | Mnemonic::Cmpm
            | Mnemonic::Cmp2
            | Mnemonic::Chk
            | Mnemonic::Chk2
            | Mnemonic::Tst
            | Mnemonic::Btst
            | Mnemonic::Bftst
            | Mnemonic::Float(FloatOperation::Fcmp | FloatOperation::Ftst)
            | Mnemonic::Trapcc
            | Mnemonic::Ftrapcc
            | Mnemonic::Ptrapcc
            | Mnemonic::Frestore
            | Mnemonic::Prestore
            | Mnemonic::Pflush
            | Mnemonic::Pflushs
            | Mnemonic::Pflushr
            | Mnemonic::Pflushn
            | Mnemonic::Ploadr
            | Mnemonic::Ploadw
            | Mnemonic::Pvalid
            | Mnemonic::Cinvl
            | Mnemonic::Cinvp
            | Mnemonic::Cpushl
            | Mnemonic::Cpushp
            | Mnemonic::Lpstop
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m68k::decode::decode_instruction;
    use crate::m68k::variants::CpuVariant;

    fn decode(words: &[u16], cpu: CpuVariant) -> Instruction {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        decode_instruction(&bytes, 0, 0, cpu).unwrap()
    }

    fn written(words: &[u16]) -> u16 {
        written_registers(&decode(words, CpuVariant::M68020))
    }

    #[test]
    fn coprocessor_instructions() {
        assert_eq!(written(&[0xF200, 0x4000]), 0); // fmove.l d0,fp0
        assert_eq!(written(&[0xF200, 0x6000]), 1); // fmove.l fp0,d0
        assert_eq!(written(&[0xF201, 0xB000]), 2); // fmove.l fpcr,d1
        assert_eq!(written(&[0xF208, 0x8400]), 0); // fmove.l a0,fpiar
        assert_eq!(written(&[0xF227, 0xE800]), 0x8000); // fmovem.x d0,-(sp)
        assert_eq!(written(&[0xF249, 0x000E, 0xFFFC]), 2); // fdbne d1
        assert_eq!(written(&[0xF241, 0x000F]), 2); // fst.b d1
        assert_eq!(written(&[0xF210, 0x7C10]), 0); // fmove.p fp0,(a0){d1}
        assert_eq!(written(&[0xF010, 0x9F31]), 0x0200); // ptestr #1,(a0),#7,a1
        let plpar = decode(&[0xF5C9], CpuVariant::M68060);
        assert_eq!(written_registers(&plpar), 0x0200);
    }

    #[test]
    fn operand_written() {
        let operand = |words: &[u16]| written_operand(&decode(words, CpuVariant::M68020));
        assert_eq!(operand(&[0xF210, 0x7C10]), Some(1)); // fmove.p fp0,(a0){d1}
        assert_eq!(operand(&[0xF210, 0x4400]), None); // fmove.s (a0),fp0
        assert_eq!(operand(&[0xF210, 0x6400]), Some(1)); // fmove.s fp0,(a0)
        assert_eq!(operand(&[0xF327]), Some(0)); // fsave -(sp)
        assert_eq!(operand(&[0xF35F]), None); // frestore (sp)+
        assert_eq!(operand(&[0xEAD0, 0x0008]), Some(0)); // bfchg (a0){0:8}
        assert_eq!(operand(&[0x44D0]), None); // move.w (a0),ccr
    }

    #[test]
    fn registers_written() {
        assert_eq!(written(&[0x2C6C, 0x6C98]), 0x4000); // movea.l (27800,a4),a6
        assert_eq!(written(&[0x2C5F]), 0xC000); // movea.l (sp)+,a6
        assert_eq!(written(&[0x4CDF, 0x4001]), 0xC001); // movem.l (sp)+,d0/a6
        assert_eq!(written(&[0x48E7, 0x0002]), 0x8000); // movem.l a6,-(sp)
        assert_eq!(written(&[0x4E5E]), 0x4000); // unlk a6
        assert_eq!(written(&[0xCD4D]), 0x6000); // exg a6,a5
        assert_eq!(written(&[0x588E]), 0x4000); // addq.l #4,a6
        assert_eq!(written(&[0x201E]), 0x4001); // move.l (a6)+,d0
        assert_eq!(written(&[0x4E7A, 0xE800]), 0x4000); // movec.l usp,a6
        assert_eq!(written(&[0x51C9, 0xFFFE]), 0x0002); // dbf d1
        assert_eq!(written(&[0x4C41, 0x0C02]), 0x0005); // divs.l d1,d2:d0
    }

    #[test]
    fn registers_only_read() {
        assert_eq!(written(&[0x2F0E]), 0x8000); // move.l a6,-(sp)
        assert_eq!(written(&[0xBDC0]), 0); // cmpa.l d0,a6
        assert_eq!(written(&[0x04D0, 0xE000]), 0); // cmp2.l (a0),a6
        assert_eq!(written(&[0x4A80]), 0); // tst.l d0
        assert_eq!(written(&[0x0100]), 0); // btst d0,d0
        assert_eq!(written(&[0x4EAE, 0xFDD8]), 0); // jsr (-552,a6)
        assert_eq!(written(&[0x3C2E, 0x0004]), 0x0040); // move.w (4,a6),d6
    }
}
