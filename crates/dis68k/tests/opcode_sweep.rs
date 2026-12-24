//! Checks the decoder against every possible 16-bit opcode word.
//!
//! `expected` is a second, deliberately separate statement of which opcodes
//! are legal, written from the encoding tables in the M68000 Family
//! Programmer's Reference Manual. It shares no code with the decoder, so a
//! wrong mask or a missing addressing-mode check shows up as a disagreement.
//! Do not "fix" a failure here by copying logic from `decode.rs`.

use dis68k::{decode_instruction, CpuVariant, Mnemonic};
use std::collections::BTreeMap;

// One bit per addressing mode: modes 0-6, then mode 7 registers 0-4.
const DN: u16 = 1 << 0;
const AN: u16 = 1 << 1;
const IND: u16 = 1 << 2;
const POST: u16 = 1 << 3;
const PRE: u16 = 1 << 4;
const DISP: u16 = 1 << 5;
const INDEX: u16 = 1 << 6;
const ABS: u16 = 0b11 << 7;
const PC: u16 = 0b11 << 9;
const IMM: u16 = 1 << 11;

const ALL: u16 = 0xFFF;
const DATA: u16 = ALL & !AN;
const MEM_ALT: u16 = IND | POST | PRE | DISP | INDEX | ABS;
const DATA_ALT: u16 = DN | MEM_ALT;
const CTRL_ALT: u16 = IND | DISP | INDEX | ABS;
const CTRL: u16 = CTRL_ALT | PC;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Expect {
    /// Not an instruction on this CPU.
    Illegal,
    /// Mnemonic (without condition or size) and length in words, given that
    /// every extension word is zero.
    Inst(&'static str, u16),
    /// A real instruction that is not implemented yet (the FPU).
    /// It must come out as data, never as some other instruction.
    Pending,
}
use Expect::*;

/// Extension words used by an EA field, or `None` if `allowed` excludes it.
/// `size` is 0 = byte, 1 = word, 2 = long.
fn ea(mode: u16, reg: u16, size: u16, allowed: u16) -> Option<u16> {
    let bit = match mode {
        0..=6 => 1 << mode,
        _ if reg < 5 => 1 << (7 + reg),
        _ => return None,
    };
    if allowed & bit == 0 {
        return None;
    }
    Some(match (mode, reg) {
        (5, _) | (6, _) | (7, 0) | (7, 2) | (7, 3) => 1,
        (7, 1) => 2,
        (7, 4) => 1 + (size == 2) as u16,
        _ => 0,
    })
}

/// `cpu` is 0 for the 68000, 1 for the 68010, 2 for the 68020 and 3 for the
/// 68030.
fn expected(op: u16, cpu: u8) -> Expect {
    let (is_010, is_020) = (cpu >= 1, cpu >= 2);
    let (mode, reg) = ((op >> 3) & 7, op & 7);
    let size = (op >> 6) & 3;
    let opmode = (op >> 6) & 7;
    let hi = (op >> 9) & 7;

    // An instruction with one EA operand plus `extra` further words.
    let with_ea = |name, size, allowed, extra| match ea(mode, reg, size, allowed) {
        Some(words) => Inst(name, 1 + words + extra),
        None => Illegal,
    };
    // One that a later CPU added.
    let added = |present, inst| if present { inst } else { Illegal };

    match op >> 12 {
        0x0 => {
            let bit_op = ["btst", "bchg", "bclr", "bset"][size as usize];
            if op & 0x100 != 0 {
                return match (mode, size) {
                    (1, _) => Inst("movep", 2),
                    (_, 0) => with_ea(bit_op, 0, DATA, 0),
                    _ => with_ea(bit_op, 0, DATA_ALT, 0),
                };
            }
            if hi == 4 {
                let allowed = if size == 0 { DATA & !IMM } else { DATA_ALT };
                return with_ea(bit_op, 0, allowed, 1);
            }
            if size == 3 {
                return match hi {
                    // With a zero extension word this is CMP2, not CHK2
                    0..=2 => added(is_020, with_ea("cmp2", 0, CTRL, 1)),
                    3 if mode < 2 => added(cpu == 2, Inst("rtm", 1)),
                    3 => added(cpu == 2, with_ea("callm", 0, CTRL, 1)),
                    6 | 7 if op & 0x3F == 0x3C => added(is_020, Inst("cas2", 3)),
                    _ => added(is_020, with_ea("cas", 0, MEM_ALT, 1)),
                };
            }
            if hi == 7 {
                return added(is_010, with_ea("moves", 0, MEM_ALT, 1));
            }
            let name = ["ori", "andi", "subi", "addi", "", "eori", "cmpi"][hi as usize];
            if op & 0x3F == 0x3C {
                // Immediate to CCR (byte) or SR (word)
                return match (hi, size) {
                    (0 | 1 | 5, 0 | 1) => Inst(name, 2),
                    _ => Illegal,
                };
            }
            let allowed = if hi == 6 && is_020 {
                DATA_ALT | PC
            } else {
                DATA_ALT
            };
            with_ea(name, size, allowed, 1 + (size == 2) as u16)
        }
        g @ 0x1..=0x3 => {
            let size = [0, 0, 2, 1][g as usize];
            let Some(src) = ea(mode, reg, size, if size == 0 { DATA } else { ALL }) else {
                return Illegal;
            };
            let dst_mode = (op >> 6) & 7;
            if dst_mode == 1 {
                return if size == 0 {
                    Illegal
                } else {
                    Inst("movea", 1 + src)
                };
            }
            match ea(dst_mode, hi, size, DATA_ALT) {
                Some(dst) => Inst("move", 1 + src + dst),
                None => Illegal,
            }
        }
        0x4 => match op {
            0x4E70 => Inst("reset", 1),
            0x4E71 => Inst("nop", 1),
            0x4E72 => Inst("stop", 2),
            0x4E73 => Inst("rte", 1),
            0x4E74 => added(is_010, Inst("rtd", 2)),
            0x4E7A | 0x4E7B => added(is_010, Inst("movec", 2)),
            0x4E75 => Inst("rts", 1),
            0x4E76 => Inst("trapv", 1),
            0x4E77 => Inst("rtr", 1),
            0x4AFC => Inst("illegal", 1),
            0x4808..=0x480F if is_020 => Inst("link", 3),
            0x4840..=0x4847 => Inst("swap", 1),
            0x4848..=0x484F => added(is_010, Inst("bkpt", 1)),
            0x4880..=0x4887 | 0x48C0..=0x48C7 => Inst("ext", 1),
            0x49C0..=0x49C7 if is_020 => Inst("extb", 1),
            0x4E40..=0x4E4F => Inst("trap", 1),
            0x4E50..=0x4E57 => Inst("link", 2),
            0x4E58..=0x4E5F => Inst("unlk", 1),
            0x4E60..=0x4E6F => Inst("move", 1),
            _ if op & 0x1C0 == 0x1C0 => with_ea("lea", 2, CTRL, 0),
            _ if op & 0x1C0 == 0x180 => with_ea("chk", 1, DATA, 0),
            _ if op & 0x1C0 == 0x100 => added(is_020, with_ea("chk", 2, DATA, 0)),
            _ if op & 0x100 != 0 => Illegal,
            _ => match op & 0xFFC0 {
                0x40C0 => with_ea("move", 1, DATA_ALT, 0),
                0x42C0 => added(is_010, with_ea("move", 1, DATA_ALT, 0)),
                0x44C0 | 0x46C0 => with_ea("move", 1, DATA, 0),
                0x4000 | 0x4040 | 0x4080 => with_ea("negx", size, DATA_ALT, 0),
                0x4200 | 0x4240 | 0x4280 => with_ea("clr", size, DATA_ALT, 0),
                0x4400 | 0x4440 | 0x4480 => with_ea("neg", size, DATA_ALT, 0),
                0x4600 | 0x4640 | 0x4680 => with_ea("not", size, DATA_ALT, 0),
                0x4800 => with_ea("nbcd", 0, DATA_ALT, 0),
                0x4840 => with_ea("pea", 2, CTRL, 0),
                0x4880 | 0x48C0 => with_ea("movem", 1, CTRL_ALT | PRE, 1),
                0x4A00 if is_020 => with_ea("tst", 0, DATA, 0),
                0x4A40 | 0x4A80 if is_020 => with_ea("tst", size, ALL, 0),
                0x4A00 | 0x4A40 | 0x4A80 => with_ea("tst", size, DATA_ALT, 0),
                0x4AC0 => with_ea("tas", 0, DATA_ALT, 0),
                // A zero extension word means unsigned, with 32-bit results
                0x4C00 => added(is_020, with_ea("mulu", 2, DATA, 1)),
                0x4C40 => added(is_020, with_ea("divu", 2, DATA, 1)),
                0x4C80 | 0x4CC0 => with_ea("movem", 1, CTRL | POST, 1),
                0x4E80 => with_ea("jsr", 2, CTRL, 0),
                0x4EC0 => with_ea("jmp", 2, CTRL, 0),
                _ => Illegal,
            },
        },
        0x5 if size == 3 => match (mode, reg) {
            (1, _) => Inst("db", 2),
            (7, 2) if is_020 => Inst("trap", 2),
            (7, 3) if is_020 => Inst("trap", 3),
            (7, 4) if is_020 => Inst("trap", 1),
            _ => with_ea("s", 0, DATA_ALT, 0),
        },
        0x5 => {
            let name = if op & 0x100 == 0 { "addq" } else { "subq" };
            with_ea(
                name,
                size,
                if size == 0 { DATA_ALT } else { DATA_ALT | AN },
                0,
            )
        }
        0x6 => {
            let name = match (op >> 8) & 0xF {
                0 => "bra",
                1 => "bsr",
                _ => "b",
            };
            match op & 0xFF {
                0x00 => Inst(name, 2),
                0xFF if is_020 => Inst(name, 3),
                0xFF => Illegal,
                _ => Inst(name, 1),
            }
        }
        0x7 if op & 0x100 == 0 => Inst("moveq", 1),
        g @ (0x8 | 0xC) => {
            let and = g == 0xC;
            match (opmode, mode) {
                (3, _) => with_ea(if and { "mulu" } else { "divu" }, 1, DATA, 0),
                (7, _) => with_ea(if and { "muls" } else { "divs" }, 1, DATA, 0),
                (4, 0 | 1) => Inst(if and { "abcd" } else { "sbcd" }, 1),
                (5, 0 | 1) | (6, 1) if and => Inst("exg", 1),
                (5, 0 | 1) if is_020 && !and => Inst("pack", 2),
                (6, 0 | 1) if is_020 && !and => Inst("unpk", 2),
                (0..=2, _) => with_ea(if and { "and" } else { "or" }, opmode, DATA, 0),
                _ => with_ea(if and { "and" } else { "or" }, opmode & 3, MEM_ALT, 0),
            }
        }
        g @ (0x9 | 0xD) => {
            let add = g == 0xD;
            match (opmode, mode) {
                (3, _) => with_ea(if add { "adda" } else { "suba" }, 1, ALL, 0),
                (7, _) => with_ea(if add { "adda" } else { "suba" }, 2, ALL, 0),
                (4..=6, 0 | 1) => Inst(if add { "addx" } else { "subx" }, 1),
                (0, _) => with_ea(if add { "add" } else { "sub" }, 0, DATA, 0),
                (1 | 2, _) => with_ea(if add { "add" } else { "sub" }, opmode, ALL, 0),
                _ => with_ea(if add { "add" } else { "sub" }, opmode & 3, MEM_ALT, 0),
            }
        }
        0xB => match (opmode, mode) {
            (3, _) => with_ea("cmpa", 1, ALL, 0),
            (7, _) => with_ea("cmpa", 2, ALL, 0),
            (4..=6, 1) => Inst("cmpm", 1),
            (4..=6, _) => with_ea("eor", opmode & 3, DATA_ALT, 0),
            (0, _) => with_ea("cmp", 0, DATA, 0),
            _ => with_ea("cmp", opmode, ALL, 0),
        },
        0xE => {
            let shifts = ["asr", "asl", "lsr", "lsl", "roxr", "roxl", "ror", "rol"];
            let left = (op >> 8) & 1;
            if size != 3 {
                return Inst(shifts[(((op >> 3) & 3) * 2 + left) as usize], 1);
            }
            if op & 0x800 == 0 {
                return with_ea(shifts[((hi & 3) * 2 + left) as usize], 1, MEM_ALT, 0);
            }
            if !is_020 {
                return Illegal;
            }
            let fields = [
                "bftst", "bfextu", "bfchg", "bfexts", "bfclr", "bfffo", "bfset", "bfins",
            ];
            let which = ((op >> 8) & 7) as usize;
            // Read-only forms also accept PC-relative operands.
            let allowed = match which {
                0 | 1 | 3 | 5 => DN | CTRL,
                _ => DN | CTRL_ALT,
            };
            with_ea(fields[which], 2, allowed, 1)
        }
        0xF if is_020 => Pending, // coprocessors
        _ => Illegal,
    }
}

fn sweep(cpu: CpuVariant, level: u8) {
    // kind of disagreement -> (how many, first opcode)
    let mut failures: BTreeMap<String, (u32, u16)> = BTreeMap::new();

    for op in 0..=0xFFFFu16 {
        let mut bytes = op.to_be_bytes().to_vec();
        bytes.extend([0u8; 20]);
        let decoded = decode_instruction(&bytes, 0, 0, cpu);

        let actual = match &decoded {
            Ok(inst) if matches!(inst.mnemonic, Mnemonic::Dc | Mnemonic::TrapA) => {
                // Data must consume exactly the word it prints.
                if inst.size_bytes == 2 {
                    Illegal
                } else {
                    Inst("dc", inst.size_bytes as u16 / 2)
                }
            }
            Ok(inst) => Inst(inst.mnemonic.name(), inst.size_bytes as u16 / 2),
            Err(_) => Illegal,
        };
        let wanted = match expected(op, level) {
            Pending => Illegal,
            other => other,
        };
        if actual != wanted {
            failures
                .entry(format!("expected {wanted:?}, decoded {actual:?}"))
                .or_insert((0, op))
                .0 += 1;
        }
    }

    if !failures.is_empty() {
        let total: u32 = failures.values().map(|f| f.0).sum();
        let list: Vec<String> = failures
            .iter()
            .map(|(what, (count, first))| format!("  {count:5}x {what} (first: ${first:04X})"))
            .collect();
        panic!("{cpu}: {total} opcodes disagree\n{}", list.join("\n"));
    }
}

#[test]
fn every_68000_opcode() {
    sweep(CpuVariant::M68000, 0);
}

#[test]
fn every_68010_opcode() {
    sweep(CpuVariant::M68010, 1);
}

#[test]
fn every_68020_opcode() {
    sweep(CpuVariant::M68020, 2);
}

/// The same integer set without CALLM and RTM.
#[test]
fn every_68030_opcode() {
    sweep(CpuVariant::M68030, 3);
}

/// `cpu_required` must be the first CPU that decodes the bytes the same way.
#[test]
fn cpu_required_is_the_first_that_decodes_it() {
    const CPUS: [CpuVariant; 3] = [CpuVariant::M68000, CpuVariant::M68010, CpuVariant::M68020];
    // Zero, scaled index, full format, a 68020 control register, 64-bit
    // multiply, and MOVES or CHK2 with an address register
    for ext in [0u16, 0x0204, 0x0170, 0x0002, 0x1402, 0x9800] {
        for op in 0..=0xFFFFu16 {
            let mut bytes = op.to_be_bytes().to_vec();
            bytes.extend(ext.to_be_bytes());
            bytes.extend(ext.to_be_bytes());
            bytes.extend([0u8; 20]);
            let on = |cpu| {
                let inst = decode_instruction(&bytes, 0, 0, cpu).ok()?;
                (inst.mnemonic != Mnemonic::Dc).then_some((
                    inst.mnemonic,
                    inst.operands,
                    inst.size_bytes,
                    inst.cpu_required,
                ))
            };
            let Some(newest) = on(CpuVariant::M68020) else {
                continue;
            };
            let first = CPUS
                .into_iter()
                .find(|&cpu| on(cpu).as_ref() == Some(&newest));
            assert_eq!(first, Some(newest.3), "${op:04X} ${ext:04X}: {newest:?}");
        }
    }
}
