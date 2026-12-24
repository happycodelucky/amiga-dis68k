//! Tracks whether A6 currently holds the exec.library base.

use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Mnemonic, Operand};

/// Bit for A6 in a MOVEM register list loaded from memory.
const MOVEM_A6: u16 = 1 << 14;

/// Follows straight-line code to tell when A6 is certain to be ExecBase.
///
/// Address 4 always holds ExecBase, so `movea.l 4.w,a6` proves what A6 is. A
/// relocated operand of 4 is different: it is offset 4 in some hunk.
/// Any instruction that could change A6, or any point that could be reached
/// from elsewhere, discards that knowledge. An unnamed call is better than a
/// wrongly named one.
#[derive(Debug, Default)]
pub struct ExecBaseTracker {
    a6_is_exec: bool,
}

impl ExecBaseTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// True if A6 holds ExecBase for the next instruction.
    pub fn a6_is_exec(&self) -> bool {
        self.a6_is_exec
    }

    /// Forget A6: a label, undecodable data, or other unknown entry point.
    pub fn reset(&mut self) {
        self.a6_is_exec = false;
    }

    /// Update the state for an instruction that has just executed.
    ///
    /// `relocated` says whether the loader patches any part of it.
    pub fn step(&mut self, inst: &Instruction, relocated: bool) {
        if loads_exec_base(inst) && !relocated {
            self.a6_is_exec = true;
        } else if ends_straight_line(inst) || may_change_a6(inst) {
            self.a6_is_exec = false;
        }
    }
}

/// `movea.l 4.w,a6`, or the same with a long address.
fn loads_exec_base(inst: &Instruction) -> bool {
    inst.mnemonic == Mnemonic::Movea
        && inst.size == Some(crate::m68k::instruction::Size::Long)
        && matches!(
            inst.operands[..],
            [
                Operand::Ea(EffectiveAddress::AbsoluteShort(4) | EffectiveAddress::AbsoluteLong(4)),
                Operand::Ea(EffectiveAddress::AddressDirect(6)),
            ]
        )
}

/// Execution does not simply continue, or passes through unknown code.
fn ends_straight_line(inst: &Instruction) -> bool {
    match inst.mnemonic {
        Mnemonic::Bra
        | Mnemonic::Bsr
        | Mnemonic::Jmp
        | Mnemonic::Rts
        | Mnemonic::Rte
        | Mnemonic::Rtr
        | Mnemonic::Rtd
        | Mnemonic::Callm
        | Mnemonic::Rtm
        | Mnemonic::Illegal
        | Mnemonic::Dc
        | Mnemonic::TrapA => true,
        // Library functions preserve A6; other subroutines may not.
        Mnemonic::Jsr => !matches!(
            inst.operands[..],
            [Operand::Ea(EffectiveAddress::AddressDisplacement(6, _))]
        ),
        _ => false,
    }
}

fn may_change_a6(inst: &Instruction) -> bool {
    let is_a6 = |op: &Operand| matches!(op, Operand::Ea(EffectiveAddress::AddressDirect(6)));

    let steps_a6 = inst.operands.iter().any(|op| {
        matches!(
            op,
            Operand::Ea(
                EffectiveAddress::AddressPostIncrement(6)
                    | EffectiveAddress::AddressPreDecrement(6)
            )
        )
    });
    let writes_a6 = match inst.mnemonic {
        Mnemonic::Cmpa | Mnemonic::Tst | Mnemonic::Cmp2 | Mnemonic::Chk2 => false,
        Mnemonic::Exg | Mnemonic::Link | Mnemonic::Unlk => inst.operands.iter().any(is_a6),
        // The destination is always the last operand
        _ => inst.operands.last().is_some_and(is_a6),
    };
    let restores_a6 = matches!(
        inst.operands[..],
        [Operand::Ea(_), Operand::RegisterList(mask)] if mask & MOVEM_A6 != 0
    );
    steps_a6 || writes_a6 || restores_a6
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m68k::decode::decode_instruction;
    use crate::m68k::variants::CpuVariant;

    const LOAD_EXEC: [u16; 2] = [0x2C78, 0x0004]; // movea.l 4.w,a6

    /// Run code after loading ExecBase and report whether A6 is still known.
    fn known_after(words: &[u16]) -> bool {
        let bytes: Vec<u8> = LOAD_EXEC
            .iter()
            .chain(words)
            .flat_map(|w| w.to_be_bytes())
            .collect();
        let mut tracker = ExecBaseTracker::new();
        let mut offset = 0;
        while offset < bytes.len() {
            let inst = decode_instruction(&bytes, offset, 0, CpuVariant::M68020).unwrap();
            tracker.step(&inst, false);
            offset += inst.size_bytes as usize;
        }
        tracker.a6_is_exec()
    }

    #[test]
    fn starts_unknown() {
        assert!(!ExecBaseTracker::new().a6_is_exec());
    }

    #[test]
    fn relocated_load_is_not_exec() {
        // movea.l $00000004,a6
        let bytes = [0x2C, 0x79, 0x00, 0x00, 0x00, 0x04];
        let inst = decode_instruction(&bytes, 0, 0, CpuVariant::M68000).unwrap();
        let mut tracker = ExecBaseTracker::new();
        tracker.step(&inst, false);
        assert!(tracker.a6_is_exec());
        // It also replaces an ExecBase that was there before
        tracker.step(&inst, true);
        assert!(!tracker.a6_is_exec());
    }

    #[test]
    fn kept_across_unrelated_code() {
        assert!(known_after(&[]));
        assert!(known_after(&[0x4EAE, 0xFDD8])); // jsr -552(a6)
        assert!(known_after(&[0x2F0E])); // move.l a6,-(sp)
        assert!(known_after(&[0x6702])); // beq.s: falls through
        assert!(known_after(&[0x4CDF, 0x3FFF])); // movem.l (sp)+,d0-d7/a0-a5
        assert!(known_after(&[0x04D0, 0xE000])); // cmp2.l (a0),a6
    }

    #[test]
    fn lost_when_a6_may_change() {
        assert!(!known_after(&[0x2C6C, 0x6C98])); // movea.l (27800,a4),a6
        assert!(!known_after(&[0x2C5F])); // movea.l (sp)+,a6
        assert!(!known_after(&[0x4CDF, 0x4000])); // movem.l (sp)+,a6
        assert!(!known_after(&[0x4E5E])); // unlk a6
        assert!(!known_after(&[0xCD4D])); // exg a6,a5
        assert!(!known_after(&[0x588E])); // addq.l #4,a6
        assert!(!known_after(&[0x201E])); // move.l (a6)+,d0
        assert!(!known_after(&[0x4E7A, 0xE800])); // movec.l usp,a6
    }

    #[test]
    fn lost_after_leaving_straight_line_code() {
        assert!(!known_after(&[0x4E75])); // rts
        assert!(!known_after(&[0x6100, 0x0010])); // bsr.w
        assert!(!known_after(&[0x4E90])); // jsr (a0)
        assert!(!known_after(&[0x4E74, 0x0004])); // rtd #4
        assert!(!known_after(&[0x06D0, 0x0000])); // callm #0,(a0)
    }
}
