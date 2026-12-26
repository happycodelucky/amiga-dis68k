use crate::m68k::addressing::{EffectiveAddress, IndexRegister};
use crate::m68k::instruction::*;

/// Options controlling assembly output formatting.
#[derive(Debug, Clone, Default)]
pub struct FormatOptions {
    /// Use uppercase mnemonics (MOVE vs move).
    pub uppercase: bool,
}

/// A formatted instruction ready for display.
pub struct FormattedInstruction {
    /// Hex bytes column (e.g., "4E75").
    pub hex_bytes: String,
    /// Mnemonic + size suffix (e.g., "move.l" or "rts").
    pub mnemonic: String,
    /// Operand string (e.g., "#$2A,d0").
    pub operands: String,
}

/// The parts of an operand that can hold an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperandPart {
    /// A branch target, an absolute address, an immediate, or a displacement.
    Main,
    /// The outer displacement of a 68020 memory-indirect operand.
    Outer,
}

impl OperandPart {
    pub(crate) const ALL: [OperandPart; 2] = [OperandPart::Main, OperandPart::Outer];
}

/// Gives the name of the address that part of an operand refers to. The first
/// argument is the operand's index.
pub type OperandNames<'a> = &'a dyn Fn(usize, OperandPart) -> Option<String>;

/// Format a decoded instruction into Motorola assembly syntax.
pub fn format_instruction(inst: &Instruction, opts: &FormatOptions) -> FormattedInstruction {
    format_instruction_with_names(inst, opts, &|_, _| None)
}

/// Like `format_instruction`, but with names in place of addresses, such as
/// `beq loc_001A` instead of `beq $0000001A`.
pub fn format_instruction_with_names(
    inst: &Instruction,
    opts: &FormatOptions,
    names: OperandNames<'_>,
) -> FormattedInstruction {
    let hex_bytes = inst
        .raw_bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>();

    let mut mnemonic = String::new();

    // Build mnemonic with condition and size suffix
    let base_name = inst.mnemonic.name();
    mnemonic.push_str(base_name);

    if inst.mnemonic.is_conditional() {
        if let Some(cond) = &inst.condition {
            mnemonic.push_str(cond.suffix());
        }
    }

    if let Some(size) = &inst.size {
        // Don't add size suffix for certain mnemonics where it's implicit
        if !matches!(
            inst.mnemonic,
            Mnemonic::Bra
                | Mnemonic::Bsr
                | Mnemonic::Bcc
                | Mnemonic::Dbcc
                | Mnemonic::Fbcc
                | Mnemonic::Fdbcc
                | Mnemonic::Pbcc
                | Mnemonic::Pdbcc
                | Mnemonic::Jmp
                | Mnemonic::Jsr
                | Mnemonic::Nop
                | Mnemonic::Rts
                | Mnemonic::Rte
                | Mnemonic::Rtr
                | Mnemonic::Trap
                | Mnemonic::Trapv
                | Mnemonic::Illegal
                | Mnemonic::Reset
                | Mnemonic::Unlk
                | Mnemonic::Moveq
                | Mnemonic::TrapA
        ) {
            mnemonic.push_str(size.suffix());
        }
    }

    if opts.uppercase {
        mnemonic = mnemonic.to_uppercase();
    }

    let operands = format_operands(inst, names);

    FormattedInstruction {
        hex_bytes,
        mnemonic,
        operands,
    }
}

fn format_operands(inst: &Instruction, names: OperandNames<'_>) -> String {
    // These follow the preceding operand without a comma
    let mut result = String::new();
    for (i, op) in inst.operands.iter().enumerate() {
        if i > 0 && !matches!(op, Operand::BitField { .. } | Operand::KFactor(_)) {
            result.push(',');
        }
        result.push_str(&format_operand(op, inst, &|part| names(i, part)));
    }
    result
}

fn format_operand(
    op: &Operand,
    inst: &Instruction,
    name: &dyn Fn(OperandPart) -> Option<String>,
) -> String {
    let branch_target = |displacement: i64| {
        let target = i64::from(inst.branch_base()) + displacement;
        name(OperandPart::Main).unwrap_or_else(|| format!("${:08X}", target as u32))
    };
    match op {
        // Data directives take a plain value, not an immediate
        Operand::Ea(EffectiveAddress::Immediate(val)) if inst.mnemonic == Mnemonic::Dc => {
            format!("${val:04X}")
        }
        Operand::Ea(ea) => format_ea(ea, name),
        Operand::RegisterList(mask) => format_register_list(*mask, inst),
        Operand::QuickImmediate(n) => format!("#{n}"),
        Operand::MoveqImmediate(n) => match name(OperandPart::Main) {
            Some(name) => format!("#{name}"),
            None => format!("#{n}"),
        },
        Operand::Displacement8(d) => branch_target(i64::from(*d)),
        Operand::Displacement16(d) => branch_target(i64::from(*d)),
        Operand::Displacement32(d) => branch_target(i64::from(*d)),
        Operand::TrapVector(n) => format!("#{n}"),
        Operand::Ccr => "ccr".to_string(),
        Operand::Sr => "sr".to_string(),
        Operand::Usp => "usp".to_string(),
        Operand::BitField { offset, width } => format_bitfield(offset, width),
        Operand::DataRegisterPair(first, second) => format!("d{first}:d{second}"),
        Operand::IndirectPair(first, second) => format!("({first}):({second})"),
        Operand::ControlRegister(register) => register.name().to_string(),
        Operand::FloatRegister(n) => format!("fp{n}"),
        Operand::FloatRegisterPair(first, second) => format!("fp{first}:fp{second}"),
        Operand::FloatRegisterList(0) => "#0".to_string(),
        Operand::FloatRegisterList(list) => {
            let mut parts = Vec::new();
            format_reg_range(&mut parts, u16::from(*list), "fp");
            parts.join("/")
        }
        Operand::FloatRegisterListIn(n) => format!("d{n}"),
        Operand::FloatControl(registers) => registers.names().collect::<Vec<_>>().join("/"),
        Operand::WideImmediate(bits) => {
            let digits = inst.size.map_or(0, |size| size.bytes() as usize * 2);
            format!("#${bits:0digits$X}")
        }
        Operand::KFactor(KFactor::Immediate(n)) => format!("{{#{n}}}"),
        Operand::KFactor(KFactor::Register(n)) => format!("{{d{n}}}"),
        Operand::MmuRegister(register) => register.name(),
        Operand::Caches(caches) => caches.name().to_string(),
    }
}

fn format_ea(ea: &EffectiveAddress, name: &dyn Fn(OperandPart) -> Option<String>) -> String {
    let named_or =
        |displacement: i32| name(OperandPart::Main).unwrap_or_else(|| displacement.to_string());
    let outer_named_or =
        |displacement: i32| name(OperandPart::Outer).unwrap_or_else(|| displacement.to_string());
    match ea {
        EffectiveAddress::DataDirect(n) => format!("d{n}"),
        EffectiveAddress::AddressDirect(n) => {
            if *n == 7 {
                "sp".to_string()
            } else {
                format!("a{n}")
            }
        }
        EffectiveAddress::AddressIndirect(n) => {
            if *n == 7 {
                "(sp)".to_string()
            } else {
                format!("(a{n})")
            }
        }
        EffectiveAddress::AddressPostIncrement(n) => {
            if *n == 7 {
                "(sp)+".to_string()
            } else {
                format!("(a{n})+")
            }
        }
        EffectiveAddress::AddressPreDecrement(n) => {
            if *n == 7 {
                "-(sp)".to_string()
            } else {
                format!("-(a{n})")
            }
        }
        EffectiveAddress::AddressDisplacement(n, disp) => {
            let reg = if *n == 7 {
                "sp".to_string()
            } else {
                format!("a{n}")
            };
            format!("({},{reg})", named_or(i32::from(*disp)))
        }
        EffectiveAddress::AddressIndex {
            reg,
            index_reg,
            index_size,
            scale,
            displacement,
        } => {
            let base = if *reg == 7 {
                "sp".to_string()
            } else {
                format!("a{reg}")
            };
            let displacement = named_or(i32::from(*displacement));
            let idx = index_reg.to_string();
            let sz = index_size.suffix();
            if *scale > 1 {
                format!("({displacement},{base},{idx}{sz}*{scale})")
            } else {
                format!("({displacement},{base},{idx}{sz})")
            }
        }
        EffectiveAddress::AbsoluteShort(addr) => match name(OperandPart::Main) {
            Some(name) => format!("({name}).w"),
            None => format!("(${addr:04X}).w"),
        },
        EffectiveAddress::AbsoluteLong(addr) => {
            name(OperandPart::Main).unwrap_or_else(|| format!("${addr:08X}"))
        }
        EffectiveAddress::PcDisplacement(disp) => format!("({},pc)", named_or(i32::from(*disp))),
        EffectiveAddress::PcIndex {
            index_reg,
            index_size,
            scale,
            displacement,
        } => {
            let displacement = named_or(i32::from(*displacement));
            let idx = index_reg.to_string();
            let sz = index_size.suffix();
            if *scale > 1 {
                format!("({displacement},pc,{idx}{sz}*{scale})")
            } else {
                format!("({displacement},pc,{idx}{sz})")
            }
        }
        EffectiveAddress::Immediate(val) => {
            if let Some(name) = name(OperandPart::Main) {
                format!("#{name}")
            } else if *val <= 0xFF {
                format!("#${val:02X}")
            } else if *val <= 0xFFFF {
                format!("#${val:04X}")
            } else {
                format!("#${val:08X}")
            }
        }

        // ─── 68020+ Extended Addressing Modes ────────────────────────────────
        EffectiveAddress::AddressBaseDisplacement {
            reg,
            base_suppressed,
            base_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let base = format_an_base(*reg, *base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("({base_disp},{base}{index})")
        }
        EffectiveAddress::AddressMemoryIndirectPost {
            reg,
            base_suppressed,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let outer_disp = outer_named_or(*outer_disp);
            let base = format_an_base(*reg, *base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("([{base_disp},{base}]{index},{outer_disp})")
        }
        EffectiveAddress::AddressMemoryIndirectPre {
            reg,
            base_suppressed,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let outer_disp = outer_named_or(*outer_disp);
            let base = format_an_base(*reg, *base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("([{base_disp},{base}{index}],{outer_disp})")
        }
        EffectiveAddress::PcBaseDisplacement {
            base_suppressed,
            base_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let base = format_pc_base(*base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("({base_disp},{base}{index})")
        }
        EffectiveAddress::PcMemoryIndirectPost {
            base_suppressed,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let outer_disp = outer_named_or(*outer_disp);
            let base = format_pc_base(*base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("([{base_disp},{base}]{index},{outer_disp})")
        }
        EffectiveAddress::PcMemoryIndirectPre {
            base_suppressed,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_disp = named_or(*base_disp);
            let outer_disp = outer_named_or(*outer_disp);
            let base = format_pc_base(*base_suppressed);
            let index = format_index_opt(index_reg, index_size, scale);
            format!("([{base_disp},{base}{index}],{outer_disp})")
        }
    }
}

/// Name an address base register, using `zaN` when it is suppressed.
fn format_an_base(reg: u8, suppressed: bool) -> String {
    match (reg, suppressed) {
        (_, true) => format!("za{reg}"),
        (7, false) => "sp".to_string(),
        (_, false) => format!("a{reg}"),
    }
}

/// Name the PC as a base, using `zpc` when it is suppressed.
fn format_pc_base(suppressed: bool) -> &'static str {
    if suppressed {
        "zpc"
    } else {
        "pc"
    }
}

/// Format a bit field specifier as {offset:width}.
fn format_bitfield(offset: &BitFieldParam, width: &BitFieldParam) -> String {
    let off_str = match offset {
        BitFieldParam::Immediate(n) => format!("{n}"),
        BitFieldParam::Register(n) => format!("d{n}"),
    };
    let wid_str = match width {
        BitFieldParam::Immediate(n) => format!("{n}"),
        BitFieldParam::Register(n) => format!("d{n}"),
    };
    format!("{{{off_str}:{wid_str}}}")
}

/// Helper to format optional index register for memory indirect modes.
fn format_index_opt(
    index_reg: &Option<IndexRegister>,
    index_size: &Option<Size>,
    scale: &u8,
) -> String {
    match (index_reg, index_size) {
        (Some(idx), Some(sz)) => {
            let idx_str: String = idx.to_string();
            let sz_str: &str = sz.suffix();
            if *scale > 1 {
                format!(",{idx_str}{sz_str}*{scale}")
            } else {
                format!(",{idx_str}{sz_str}")
            }
        }
        _ => String::new(),
    }
}

/// Format a MOVEM register list bitmask into d0-d7/a0-a7 notation.
///
/// The bitmask layout depends on whether the destination is predecrement:
/// - Normal (register-to-memory, memory-to-register):
///   bit 0=D0, bit 1=D1, ..., bit 7=D7, bit 8=A0, ..., bit 15=A7
/// - Predecrement -(An):
///   bit 0=A7, bit 1=A6, ..., bit 7=A0, bit 8=D7, ..., bit 15=D0
fn format_register_list(mask: u16, inst: &Instruction) -> String {
    // Check if this is a predecrement MOVEM (register-to-memory with -(An))
    let is_predecrement = inst.mnemonic == Mnemonic::Movem
        && inst.operands.len() == 2
        && matches!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::AddressPreDecrement(_))
        );

    let effective_mask = if is_predecrement {
        reverse_bits_16(mask)
    } else {
        mask
    };

    // Legal but pointless; assemblers write it as an immediate zero
    if mask == 0 {
        return "#0".to_string();
    }

    let mut parts = Vec::new();

    // Data registers (bits 0-7)
    format_reg_range(&mut parts, effective_mask & 0xFF, "d");
    // Address registers (bits 8-15)
    format_reg_range(&mut parts, (effective_mask >> 8) & 0xFF, "a");

    parts.join("/")
}

fn format_reg_range(parts: &mut Vec<String>, mask: u16, prefix: &str) {
    let mut i = 0u8;
    while i < 8 {
        if (mask & (1 << i)) != 0 {
            let start = i;
            while i < 7 && (mask & (1 << (i + 1))) != 0 {
                i += 1;
            }
            if i > start {
                parts.push(format!("{prefix}{start}-{prefix}{i}"));
            } else {
                parts.push(format!("{prefix}{start}"));
            }
        }
        i += 1;
    }
}

fn reverse_bits_16(val: u16) -> u16 {
    let mut result = 0u16;
    for i in 0..16 {
        if (val & (1 << i)) != 0 {
            result |= 1 << (15 - i);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m68k::variants::CpuVariant;

    fn make_inst(mnemonic: Mnemonic, size: Option<Size>, operands: Vec<Operand>) -> Instruction {
        Instruction {
            address: 0,
            size_bytes: 2,
            raw_bytes: vec![0; 2],
            mnemonic,
            size,
            condition: None,
            extension_offsets: vec![None; operands.len()],
            operands,
            cpus: CpuVariant::M68000.into(),
        }
    }

    #[test]
    fn format_rts() {
        let inst = make_inst(Mnemonic::Rts, None, vec![]);
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.mnemonic, "rts");
        assert_eq!(fmt.operands, "");
    }

    #[test]
    fn format_move_long() {
        let inst = make_inst(
            Mnemonic::Move,
            Some(Size::Long),
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(0)),
                Operand::Ea(EffectiveAddress::DataDirect(1)),
            ],
        );
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.mnemonic, "move.l");
        assert_eq!(fmt.operands, "d0,d1");
    }

    #[test]
    fn format_jsr_displacement() {
        let inst = make_inst(
            Mnemonic::Jsr,
            None,
            vec![Operand::Ea(EffectiveAddress::AddressDisplacement(6, -552))],
        );
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.mnemonic, "jsr");
        assert_eq!(fmt.operands, "(-552,a6)");
    }

    #[test]
    fn format_absolute_short() {
        let inst = make_inst(
            Mnemonic::Movea,
            Some(Size::Long),
            vec![
                Operand::Ea(EffectiveAddress::AbsoluteShort(4)),
                Operand::Ea(EffectiveAddress::AddressDirect(6)),
            ],
        );
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.operands, "($0004).w,a6");
    }

    #[test]
    fn format_uppercase() {
        let inst = make_inst(Mnemonic::Nop, None, vec![]);
        let fmt = format_instruction(&inst, &FormatOptions { uppercase: true });
        assert_eq!(fmt.mnemonic, "NOP");
    }

    #[test]
    fn names_replace_addresses() {
        let text = |operand: Operand, name: Option<&str>| {
            // Where a branch counts from depends on its length
            let size_bytes = match operand {
                Operand::Displacement16(_) => 4,
                Operand::Displacement32(_) => 6,
                _ => 2,
            };
            let inst = Instruction {
                size_bytes,
                ..make_inst(Mnemonic::Jsr, None, vec![operand])
            };
            let names = |_, part| {
                name.filter(|_| part == OperandPart::Main)
                    .map(str::to_string)
            };
            format_instruction_with_names(&inst, &FormatOptions::default(), &names).operands
        };
        let suppressed_index = EffectiveAddress::PcBaseDisplacement {
            base_suppressed: false,
            base_disp: 6,
            index_reg: None,
            index_size: None,
            scale: 1,
        };
        let cases = [
            // The instruction is at 0, so the target is 0 + 2 + 6
            (Operand::Displacement8(6), "$00000008", "x"),
            (Operand::Displacement16(6), "$00000008", "x"),
            (Operand::Displacement32(6), "$00000008", "x"),
            (
                Operand::Ea(EffectiveAddress::AbsoluteLong(6)),
                "$00000006",
                "x",
            ),
            (Operand::Ea(EffectiveAddress::Immediate(6)), "#$06", "#x"),
            (
                Operand::Ea(EffectiveAddress::PcDisplacement(6)),
                "(6,pc)",
                "(x,pc)",
            ),
            (Operand::Ea(suppressed_index), "(6,pc)", "(x,pc)"),
        ];
        for (operand, plain, named) in cases {
            assert_eq!(text(operand.clone(), None), plain);
            assert_eq!(text(operand, Some("x")), named);
        }
    }

    #[test]
    fn indirect_operands_have_two_names() {
        let operand = EffectiveAddress::AddressMemoryIndirectPre {
            reg: 0,
            base_suppressed: false,
            base_disp: 2,
            outer_disp: 4,
            index_reg: None,
            index_size: None,
            scale: 1,
        };
        let inst = make_inst(Mnemonic::Jsr, None, vec![Operand::Ea(operand)]);
        let names = |_, part| Some(format!("{part:?}"));
        let named = format_instruction_with_names(&inst, &FormatOptions::default(), &names);
        assert_eq!(named.operands, "([Main,a0],Outer)");
        let plain = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(plain.operands, "([2,a0],4)");
    }

    #[test]
    fn format_a7_as_sp() {
        let inst = make_inst(
            Mnemonic::Move,
            Some(Size::Long),
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(0)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(7)),
            ],
        );
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.operands, "d0,-(sp)");
    }

    #[test]
    fn format_trap_a() {
        let inst = make_inst(
            Mnemonic::TrapA,
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(0x123))],
        );
        let fmt = format_instruction(&inst, &FormatOptions::default());
        assert_eq!(fmt.mnemonic, "trapa");
        assert_eq!(fmt.operands, "#$0123");
    }
}
