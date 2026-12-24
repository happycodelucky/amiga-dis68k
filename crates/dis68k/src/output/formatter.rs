use crate::m68k::addressing::{EffectiveAddress, IndexRegister};
use crate::m68k::instruction::*;
use crate::symbols::resolver::SymbolResolver;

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

/// Format a decoded instruction into Motorola assembly syntax.
pub fn format_instruction(inst: &Instruction, opts: &FormatOptions) -> FormattedInstruction {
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

    let operands = format_operands(inst, opts);

    FormattedInstruction {
        hex_bytes,
        mnemonic,
        operands,
    }
}

/// Format a decoded instruction with symbol resolution for branch targets.
///
/// Like `format_instruction`, but displacement operands are resolved to
/// label names when possible (e.g., `beq loc_001A` instead of `beq $0000001A`).
pub fn format_instruction_with_resolver(
    inst: &Instruction,
    opts: &FormatOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> FormattedInstruction {
    let hex_bytes = inst
        .raw_bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>();

    let mut mnemonic = String::new();

    let base_name = inst.mnemonic.name();
    mnemonic.push_str(base_name);

    if inst.mnemonic.is_conditional() {
        if let Some(cond) = &inst.condition {
            mnemonic.push_str(cond.suffix());
        }
    }

    if let Some(size) = &inst.size {
        if !matches!(
            inst.mnemonic,
            Mnemonic::Bra
                | Mnemonic::Bsr
                | Mnemonic::Bcc
                | Mnemonic::Dbcc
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

    let operands = format_operands_with_resolver(inst, opts, resolver);

    FormattedInstruction {
        hex_bytes,
        mnemonic,
        operands,
    }
}

fn format_operands_with_resolver(
    inst: &Instruction,
    opts: &FormatOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> String {
    if inst.operands.is_empty() {
        return String::new();
    }

    // BitField operands concatenate directly (no comma) to the preceding operand
    let mut result = String::new();
    for (i, op) in inst.operands.iter().enumerate() {
        if i > 0 && !matches!(op, Operand::BitField { .. }) {
            result.push(',');
        }
        result.push_str(&format_operand_with_resolver(op, inst, opts, resolver));
    }
    result
}

fn format_operand_with_resolver(
    op: &Operand,
    inst: &Instruction,
    opts: &FormatOptions,
    resolver: Option<&dyn SymbolResolver>,
) -> String {
    match op {
        Operand::Displacement8(d) => {
            let target = (inst.address as i32) + 2 + (*d as i32);
            if let Some(res) = resolver {
                if target >= 0 {
                    if let Some(label) = res.resolve_address(target as u32) {
                        return label;
                    }
                }
            }
            format!("${target:08X}")
        }
        Operand::Displacement16(d) => {
            let target = (inst.address as i32) + 2 + (*d as i32);
            if let Some(res) = resolver {
                if target >= 0 {
                    if let Some(label) = res.resolve_address(target as u32) {
                        return label;
                    }
                }
            }
            format!("${target:08X}")
        }
        Operand::Displacement32(d) => {
            let target = (inst.address as i64) + 2 + (*d as i64);
            if let Some(res) = resolver {
                if target >= 0 {
                    if let Some(label) = res.resolve_address(target as u32) {
                        return label;
                    }
                }
            }
            format!("${target:08X}")
        }
        // All other operands delegate to the original formatter
        _ => format_operand(op, inst, opts),
    }
}

fn format_operands(inst: &Instruction, opts: &FormatOptions) -> String {
    if inst.operands.is_empty() {
        return String::new();
    }

    // BitField operands concatenate directly (no comma) to the preceding operand
    let mut result = String::new();
    for (i, op) in inst.operands.iter().enumerate() {
        if i > 0 && !matches!(op, Operand::BitField { .. }) {
            result.push(',');
        }
        result.push_str(&format_operand(op, inst, opts));
    }
    result
}

fn format_operand(op: &Operand, inst: &Instruction, _opts: &FormatOptions) -> String {
    match op {
        Operand::Ea(ea) => format_ea(ea),
        Operand::RegisterList(mask) => format_register_list(*mask, inst),
        Operand::QuickImmediate(n) => format!("#{n}"),
        Operand::MoveqImmediate(n) => {
            if *n >= 0 {
                format!("#{n}")
            } else {
                // Show as signed decimal
                format!("#{n}")
            }
        }
        Operand::Displacement8(d) => {
            // Branch target = PC + 2 + displacement
            // (PC is address of opcode word + 2 at the time displacement is applied)
            let target = (inst.address as i32) + 2 + (*d as i32);
            format!("${target:08X}")
        }
        Operand::Displacement16(d) => {
            let target = (inst.address as i32) + 2 + (*d as i32);
            format!("${target:08X}")
        }
        Operand::Displacement32(d) => {
            let target = (inst.address as i64) + 2 + (*d as i64);
            format!("${target:08X}")
        }
        Operand::TrapVector(n) => format!("#{n}"),
        Operand::Ccr => "ccr".to_string(),
        Operand::Sr => "sr".to_string(),
        Operand::Usp => "usp".to_string(),
        Operand::BitField { offset, width } => format_bitfield(offset, width),
    }
}

fn format_ea(ea: &EffectiveAddress) -> String {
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
            format!("({disp},{reg})")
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
            let idx = index_reg.to_string();
            let sz = index_size.suffix();
            if *scale > 1 {
                format!("({displacement},{base},{idx}{sz}*{scale})")
            } else {
                format!("({displacement},{base},{idx}{sz})")
            }
        }
        EffectiveAddress::AbsoluteShort(addr) => format!("(${addr:04X}).w"),
        EffectiveAddress::AbsoluteLong(addr) => format!("${addr:08X}"),
        EffectiveAddress::PcDisplacement(disp) => format!("({disp},pc)"),
        EffectiveAddress::PcIndex {
            index_reg,
            index_size,
            scale,
            displacement,
        } => {
            let idx = index_reg.to_string();
            let sz = index_size.suffix();
            if *scale > 1 {
                format!("({displacement},pc,{idx}{sz}*{scale})")
            } else {
                format!("({displacement},pc,{idx}{sz})")
            }
        }
        EffectiveAddress::Immediate(val) => {
            if *val <= 0xFF {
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
            base_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base = if *reg == 7 {
                "sp".to_string()
            } else {
                format!("a{reg}")
            };
            match (index_reg, index_size) {
                (Some(idx), Some(sz)) => {
                    let idx_str = idx.to_string();
                    let sz_str = sz.suffix();
                    if *scale > 1 {
                        format!("({base_disp},{base},{idx_str}{sz_str}*{scale})")
                    } else {
                        format!("({base_disp},{base},{idx_str}{sz_str})")
                    }
                }
                _ => format!("({base_disp},{base})"),
            }
        }

        EffectiveAddress::AddressMemoryIndirectPost {
            reg,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_str = match reg {
                Some(r) if *r == 7 => "sp",
                Some(r) => {
                    return format!(
                        "([{base_disp},a{r}]{},{})",
                        format_index_opt(index_reg, index_size, scale),
                        outer_disp
                    )
                }
                None => {
                    return format!(
                        "([{base_disp}]{},{})",
                        format_index_opt(index_reg, index_size, scale),
                        outer_disp
                    )
                }
            };
            format!(
                "([{base_disp},{base_str}]{},{})",
                format_index_opt(index_reg, index_size, scale),
                outer_disp
            )
        }

        EffectiveAddress::AddressMemoryIndirectPre {
            reg,
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            let base_str = match reg {
                Some(r) if *r == 7 => "sp",
                Some(r) => {
                    return format!(
                        "([{base_disp},a{r}{}],{})",
                        format_index_opt(index_reg, index_size, scale),
                        outer_disp
                    )
                }
                None => {
                    return format!(
                        "([{base_disp}{}],{})",
                        format_index_opt(index_reg, index_size, scale),
                        outer_disp
                    )
                }
            };
            format!(
                "([{base_disp},{base_str}{}],{})",
                format_index_opt(index_reg, index_size, scale),
                outer_disp
            )
        }

        EffectiveAddress::PcBaseDisplacement {
            base_disp,
            index_reg,
            index_size,
            scale,
        } => match (index_reg, index_size) {
            (Some(idx), Some(sz)) => {
                let idx_str = idx.to_string();
                let sz_str = sz.suffix();
                if *scale > 1 {
                    format!("({base_disp},pc,{idx_str}{sz_str}*{scale})")
                } else {
                    format!("({base_disp},pc,{idx_str}{sz_str})")
                }
            }
            _ => format!("({base_disp},pc)"),
        },

        EffectiveAddress::PcMemoryIndirectPost {
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            format!(
                "([{base_disp},pc]{},{})",
                format_index_opt(index_reg, index_size, scale),
                outer_disp
            )
        }

        EffectiveAddress::PcMemoryIndirectPre {
            base_disp,
            outer_disp,
            index_reg,
            index_size,
            scale,
        } => {
            format!(
                "([{base_disp},pc{}],{})",
                format_index_opt(index_reg, index_size, scale),
                outer_disp
            )
        }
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
            operands,
            cpu_required: CpuVariant::M68000,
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
    fn format_branch_with_resolver() {
        use crate::symbols::resolver::AutoLabelResolver;

        let mut inst = make_inst(
            Mnemonic::Bcc,
            Some(Size::Byte),
            vec![Operand::Displacement8(6)],
        );
        inst.condition = Some(Condition::Eq);
        // address=0, target = 0 + 2 + 6 = 8
        let resolver = AutoLabelResolver::from_targets(vec![8]);
        let fmt =
            format_instruction_with_resolver(&inst, &FormatOptions::default(), Some(&resolver));
        assert_eq!(fmt.mnemonic, "beq");
        assert_eq!(fmt.operands, "loc_0008");
    }

    #[test]
    fn format_branch_without_resolver_unchanged() {
        let mut inst = make_inst(
            Mnemonic::Bcc,
            Some(Size::Byte),
            vec![Operand::Displacement8(6)],
        );
        inst.condition = Some(Condition::Eq);
        let fmt = format_instruction_with_resolver(&inst, &FormatOptions::default(), None);
        assert_eq!(fmt.operands, "$00000008");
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
