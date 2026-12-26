use super::addressing::{EaClass, EffectiveAddress, IndexRegister};
use super::instruction::*;
use super::variants::{CpuSet, CpuVariant};
use super::{fpu, mmu};

/// Errors during instruction decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Not enough bytes to decode the instruction.
    UnexpectedEof { address: u32, needed: usize },
    /// Unrecognized opcode word.
    UnknownOpcode { address: u32, opcode: u16 },
    /// Invalid effective address mode/register combination.
    InvalidEa { address: u32, mode: u8, reg: u8 },
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::UnexpectedEof { address, needed } => {
                write!(f, "at ${address:08X}: need {needed} more bytes")
            }
            DecodeError::UnknownOpcode { address, opcode } => {
                write!(f, "at ${address:08X}: unknown opcode ${opcode:04X}")
            }
            DecodeError::InvalidEa { address, mode, reg } => {
                write!(f, "at ${address:08X}: invalid EA mode={mode} reg={reg}")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Internal decode state wrapping a byte slice with position tracking.
pub(super) struct DecodeCtx<'a> {
    data: &'a [u8],
    base_address: u32,
    pos: usize,
    start: usize,
    pub(super) cpu: CpuVariant,
    /// Where the extension words of each operand began, in decoding order.
    extension_starts: Vec<usize>,
}

impl<'a> DecodeCtx<'a> {
    fn new(data: &'a [u8], offset: usize, base_address: u32, cpu: CpuVariant) -> Self {
        DecodeCtx {
            data,
            base_address,
            pos: offset,
            start: offset,
            cpu,
            extension_starts: Vec::new(),
        }
    }

    fn address(&self) -> u32 {
        self.base_address + self.start as u32
    }

    #[allow(dead_code)]
    fn current_pc(&self) -> u32 {
        self.base_address + self.pos as u32
    }

    fn bytes_consumed(&self) -> usize {
        self.pos - self.start
    }

    fn raw_bytes(&self) -> Vec<u8> {
        self.data[self.start..self.pos].to_vec()
    }

    pub(super) fn read_u16(&mut self) -> Result<u16, DecodeError> {
        if self.pos + 2 > self.data.len() {
            return Err(DecodeError::UnexpectedEof {
                address: self.address(),
                needed: 2,
            });
        }
        let val = u16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(val)
    }

    pub(super) fn read_u32(&mut self) -> Result<u32, DecodeError> {
        if self.pos + 4 > self.data.len() {
            return Err(DecodeError::UnexpectedEof {
                address: self.address(),
                needed: 4,
            });
        }
        let val = u32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(val)
    }

    /// Decode a standard 6-bit effective address field.
    ///
    /// The 68k encodes EA as mode(3 bits) + register(3 bits). For most
    /// instructions, these come from bits 5-3 (mode) and 2-0 (register)
    /// of the opcode word. Extension words follow as needed.
    ///
    /// `allowed` lists the modes this instruction accepts. Anything else is
    /// rejected before extension words are read.
    pub(super) fn decode_ea(
        &mut self,
        mode: u8,
        reg: u8,
        size: Size,
        allowed: EaClass,
    ) -> Result<EffectiveAddress, DecodeError> {
        if !allowed.contains(mode, reg) {
            return Err(DecodeError::InvalidEa {
                address: self.address(),
                mode,
                reg,
            });
        }
        if mode >= 5 {
            self.extension_starts.push(self.bytes_consumed());
        }
        match mode {
            0 => Ok(EffectiveAddress::DataDirect(reg)),
            1 => Ok(EffectiveAddress::AddressDirect(reg)),
            2 => Ok(EffectiveAddress::AddressIndirect(reg)),
            3 => Ok(EffectiveAddress::AddressPostIncrement(reg)),
            4 => Ok(EffectiveAddress::AddressPreDecrement(reg)),
            5 => {
                let disp = self.read_u16()? as i16;
                Ok(EffectiveAddress::AddressDisplacement(reg, disp))
            }
            6 => {
                let ext = self.read_u16()?;
                self.decode_index_ea_reg(reg, ext)
            }
            7 => match reg {
                0 => {
                    let addr = self.read_u16()?;
                    Ok(EffectiveAddress::AbsoluteShort(addr))
                }
                1 => {
                    let addr = self.read_u32()?;
                    Ok(EffectiveAddress::AbsoluteLong(addr))
                }
                2 => {
                    let disp = self.read_u16()? as i16;
                    Ok(EffectiveAddress::PcDisplacement(disp))
                }
                3 => {
                    let ext = self.read_u16()?;
                    self.decode_index_ea_pc(ext)
                }
                4 => {
                    let imm = match size {
                        Size::Byte => {
                            let w = self.read_u16()?;
                            (w & 0xFF) as u32
                        }
                        Size::Word => self.read_u16()? as u32,
                        Size::Long => self.read_u32()?,
                        // The FPU's decoder reads these itself
                        _ => {
                            return Err(DecodeError::InvalidEa {
                                address: self.address(),
                                mode,
                                reg,
                            })
                        }
                    };
                    Ok(EffectiveAddress::Immediate(imm))
                }
                _ => Err(DecodeError::InvalidEa {
                    address: self.address(),
                    mode,
                    reg,
                }),
            },
            _ => Err(DecodeError::InvalidEa {
                address: self.address(),
                mode,
                reg,
            }),
        }
    }

    fn decode_index_ea_reg(
        &mut self,
        base_reg: u8,
        ext: u16,
    ) -> Result<EffectiveAddress, DecodeError> {
        // Bit 8 = 0: brief format (68000), bit 8 = 1: full format (68020+)
        let is_full = (ext & 0x0100) != 0;

        if !is_full {
            return self.decode_brief_extension(Some(base_reg), ext, false);
        }

        if !cpu_supports(self, CpuVariant::M68020) {
            return Err(DecodeError::InvalidEa {
                address: self.address(),
                mode: 6,
                reg: base_reg,
            });
        }

        self.decode_full_extension(Some(base_reg), ext)
    }

    fn decode_index_ea_pc(&mut self, ext: u16) -> Result<EffectiveAddress, DecodeError> {
        // Bit 8 = 0: brief format (68000), bit 8 = 1: full format (68020+)
        let is_full = (ext & 0x0100) != 0;

        if !is_full {
            return self.decode_brief_extension(None, ext, true);
        }

        if !cpu_supports(self, CpuVariant::M68020) {
            return Err(DecodeError::InvalidEa {
                address: self.address(),
                mode: 7,
                reg: 3,
            });
        }

        self.decode_full_extension(None, ext)
    }

    /// Decode 68000 brief extension word format.
    /// base_reg: Some(reg) for An-relative, None for PC-relative
    fn decode_brief_extension(
        &self,
        base_reg: Option<u8>,
        ext: u16,
        is_pc_relative: bool,
    ) -> Result<EffectiveAddress, DecodeError> {
        let index_reg_num = ((ext >> 12) & 0x7) as u8;
        let index_is_addr = (ext & 0x8000) != 0;
        let index_size = if (ext & 0x0800) != 0 {
            Size::Long
        } else {
            Size::Word
        };
        // The 68000 and 68010 have no scaled indexing and ignore these bits
        let scale = if cpu_supports(self, CpuVariant::M68020) {
            1 << ((ext >> 9) & 0x3)
        } else {
            1
        };
        let disp = (ext & 0xFF) as i8;
        let index_reg = if index_is_addr {
            IndexRegister::Address(index_reg_num)
        } else {
            IndexRegister::Data(index_reg_num)
        };

        Ok(if is_pc_relative {
            EffectiveAddress::PcIndex {
                index_reg,
                index_size,
                scale,
                displacement: disp,
            }
        } else {
            EffectiveAddress::AddressIndex {
                reg: base_reg.unwrap(),
                index_reg,
                index_size,
                scale,
                displacement: disp,
            }
        })
    }

    /// Decode 68020+ full extension word format.
    /// base_reg: Some(reg) for An-relative, None for PC-relative
    fn decode_full_extension(
        &mut self,
        base_reg: Option<u8>,
        ext: u16,
    ) -> Result<EffectiveAddress, DecodeError> {
        let base_suppressed = (ext & 0x0080) != 0;
        let index_suppressed = (ext & 0x0040) != 0;
        let bd_size = (ext >> 4) & 0x3; // Base displacement size
        let i_is = ext & 0x7; // Index/indirect selection

        // Encodings the manual marks as reserved: bit 3 set, base displacement
        // size 0, I/IS 4, and post-indexing without an index register.
        if (ext & 0x0008) != 0 || bd_size == 0 || i_is == 4 || (index_suppressed && i_is > 4) {
            return Err(DecodeError::InvalidEa {
                address: self.address(),
                mode: if base_reg.is_some() { 6 } else { 7 },
                reg: base_reg.unwrap_or(3),
            });
        }

        let base_disp = self.read_sized_displacement(bd_size)?;

        let index_reg_num = ((ext >> 12) & 0x7) as u8;
        let (index_reg, index_size) = if index_suppressed {
            (None, None)
        } else {
            let index = if (ext & 0x8000) != 0 {
                IndexRegister::Address(index_reg_num)
            } else {
                IndexRegister::Data(index_reg_num)
            };
            let size = if (ext & 0x0800) != 0 {
                Size::Long
            } else {
                Size::Word
            };
            (Some(index), Some(size))
        };
        let scale = 1 << ((ext >> 9) & 0x3);

        if i_is == 0 {
            // No memory indirection
            return Ok(match base_reg {
                Some(reg) => EffectiveAddress::AddressBaseDisplacement {
                    reg,
                    base_suppressed,
                    base_disp,
                    index_reg,
                    index_size,
                    scale,
                },
                None => EffectiveAddress::PcBaseDisplacement {
                    base_suppressed,
                    base_disp,
                    index_reg,
                    index_size,
                    scale,
                },
            });
        }

        // Memory indirect. The low two bits size the outer displacement the
        // same way bd_size does; bit 2 selects post-indexing.
        let outer_disp = self.read_sized_displacement(i_is & 0x3)?;
        let postindexed = (i_is & 0x4) != 0;

        Ok(match (base_reg, postindexed) {
            (Some(reg), true) => EffectiveAddress::AddressMemoryIndirectPost {
                reg,
                base_suppressed,
                base_disp,
                outer_disp,
                index_reg,
                index_size,
                scale,
            },
            (Some(reg), false) => EffectiveAddress::AddressMemoryIndirectPre {
                reg,
                base_suppressed,
                base_disp,
                outer_disp,
                index_reg,
                index_size,
                scale,
            },
            (None, true) => EffectiveAddress::PcMemoryIndirectPost {
                base_suppressed,
                base_disp,
                outer_disp,
                index_reg,
                index_size,
                scale,
            },
            (None, false) => EffectiveAddress::PcMemoryIndirectPre {
                base_suppressed,
                base_disp,
                outer_disp,
                index_reg,
                index_size,
                scale,
            },
        })
    }

    /// Read a displacement whose size code is 1 = null, 2 = word, 3 = long.
    fn read_sized_displacement(&mut self, size_code: u16) -> Result<i32, DecodeError> {
        match size_code {
            2 => Ok(self.read_u16()? as i16 as i32),
            3 => Ok(self.read_u32()? as i32),
            _ => Ok(0),
        }
    }

    pub(super) fn make_inst(
        &self,
        mnemonic: Mnemonic,
        size: Option<Size>,
        condition: Option<Condition>,
        operands: Vec<Operand>,
        cpus: impl Into<CpuSet>,
    ) -> Instruction {
        // An addressing mode can need a later CPU than the instruction itself
        let modes = operands.iter().filter_map(|operand| match operand {
            Operand::Ea(ea) => Some(CpuSet::from(ea.min_cpu())),
            _ => None,
        });
        let cpus = modes.fold(cpus.into(), CpuSet::and);
        Instruction {
            address: self.address(),
            size_bytes: self.bytes_consumed() as u8,
            raw_bytes: self.raw_bytes(),
            mnemonic,
            size,
            condition,
            extension_offsets: self.extension_offsets(&operands),
            operands,
            cpus,
        }
    }

    /// Match the recorded extension words with the operands they belong to.
    ///
    /// Operands are encoded in the order they are written. Matching starts from
    /// the last one because a leading immediate may not have been recorded: the
    /// bit number of `btst #n,<ea>` is read directly.
    fn extension_offsets(&self, operands: &[Operand]) -> Vec<Option<u8>> {
        let mut starts = self.extension_starts.iter().rev();
        let mut offsets: Vec<_> = operands
            .iter()
            .rev()
            .map(|operand| match operand {
                Operand::Ea(ea) if ea.has_extension() => starts.next().map(|&start| start as u8),
                _ => None,
            })
            .collect();
        offsets.reverse();
        offsets
    }
}

/// Decode a single instruction from the given byte slice.
///
/// - `data`: the raw bytes of the code hunk
/// - `offset`: byte offset into `data` where decoding starts
/// - `base_address`: the logical address of the start of `data` (for PC-relative calculations)
/// - `cpu`: the CPU variant, controlling which instructions are recognized
///
/// Returns the decoded `Instruction` or a `DecodeError`. On error,
/// the caller should emit a `dc.w` for the unrecognized word and
/// advance by 2 bytes.
pub fn decode_instruction(
    data: &[u8],
    offset: usize,
    base_address: u32,
    cpu: CpuVariant,
) -> Result<Instruction, DecodeError> {
    let mut ctx = DecodeCtx::new(data, offset, base_address, cpu);
    let opcode = ctx.read_u16()?;

    // Two-level dispatch: first on bits 15-12
    match (opcode >> 12) & 0xF {
        0x0 => decode_group0(&mut ctx, opcode),
        0x1 => decode_move(&mut ctx, opcode, Size::Byte),
        0x2 => decode_move(&mut ctx, opcode, Size::Long),
        0x3 => decode_move(&mut ctx, opcode, Size::Word),
        0x4 => decode_group4(&mut ctx, opcode),
        0x5 => decode_group5(&mut ctx, opcode),
        0x6 => decode_group6(&mut ctx, opcode),
        0x7 => decode_moveq(&mut ctx, opcode),
        0x8 => decode_group8(&mut ctx, opcode),
        0x9 => decode_group9(&mut ctx, opcode),
        0xA => decode_trap_a(&mut ctx, opcode),
        0xB => decode_group_b(&mut ctx, opcode),
        0xC => decode_group_c(&mut ctx, opcode),
        0xD => decode_group_d(&mut ctx, opcode),
        0xE => decode_group_e(&mut ctx, opcode),
        0xF => decode_coprocessor(&mut ctx, opcode),
        _ => unreachable!(),
    }
}

// ─── Group F: coprocessors ───────────────────────────────────────

/// Bits 11-9 are the coprocessor's number: 0 for the MMU and 1 for the FPU.
/// The 68040 and 68060 have no others, and use their numbers for more
/// instructions.
fn decode_coprocessor(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let decoded = match (opcode >> 9) & 0x7 {
        0 => mmu::decode_mmu(ctx, opcode)?,
        1 => fpu::decode_fpu(ctx, opcode)?,
        _ => mmu::decode_later(ctx, opcode)?,
    };
    // Whatever the other CPUs have is data on this one
    let decoded = decoded.filter(|inst| inst.cpus.contains(ctx.cpu));
    Ok(decoded.unwrap_or_else(|| make_dc_word(ctx, opcode)))
}

fn decode_trap_a(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let trap_num = opcode & 0x0FFF;
    Ok(ctx.make_inst(
        Mnemonic::TrapA,
        None,
        None,
        vec![Operand::Ea(EffectiveAddress::Immediate(trap_num as u32))],
        CpuVariant::M68000,
    ))
}

// ─── Group 0: Immediate operations + bit ops ─────────────────────

fn decode_group0(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // Check for dynamic bit operations first (bit 8 set = register bit number)
    if (opcode & 0x0100) != 0 && (opcode & 0x0038) != 0x0008 {
        // BTST/BCHG/BCLR/BSET Dn,<ea>
        return decode_bit_dynamic(ctx, opcode);
    }

    // MOVEP: 0000_rrr_1mm_001_aaa (bit 8 set, EA mode = 001)
    if (opcode & 0x0100) != 0 && (opcode & 0x0038) == 0x0008 {
        return decode_movep(ctx, opcode);
    }

    // CAS2 takes the place of CAS with an immediate operand
    if opcode == 0x0CFC || opcode == 0x0EFC {
        return decode_cas2(ctx, opcode);
    }

    // CAS shares its prefix with the immediate ops but has size bits 11
    if (opcode & 0x08C0) == 0x08C0 && (opcode & 0x0600) != 0 {
        return decode_cas(ctx, opcode);
    }

    // CMP2, CHK2, CALLM and RTM share it too
    if (opcode & 0x09C0) == 0x00C0 {
        return if (opcode & 0x0600) == 0x0600 {
            decode_module(ctx, opcode)
        } else {
            decode_bounds(ctx, opcode)
        };
    }

    // Static bit ops or immediate ops based on bits 11-9
    let sub = ((opcode >> 9) & 0x7) as u8;
    match sub {
        0b000 => decode_ori(ctx, opcode),
        0b001 => decode_andi(ctx, opcode),
        0b010 => decode_subi(ctx, opcode),
        0b011 => decode_addi(ctx, opcode),
        0b100 => decode_bit_static(ctx, opcode),
        0b101 => decode_eori(ctx, opcode),
        0b110 => decode_cmpi(ctx, opcode),
        0b111 => decode_moves(ctx, opcode),
        _ => unreachable!(),
    }
}

fn decode_ori(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // ORI to CCR
    if mode == 7 && reg == 4 && size == Size::Byte {
        let imm = read_immediate(ctx, Size::Byte)?;
        return Ok(ctx.make_inst(
            Mnemonic::Ori,
            Some(Size::Byte),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Ccr],
            CpuVariant::M68000,
        ));
    }
    // ORI to SR
    if mode == 7 && reg == 4 && size == Size::Word {
        let imm = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Ori,
            Some(Size::Word),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Sr],
            CpuVariant::M68000,
        ));
    }

    let imm = read_immediate(ctx, size)?;
    let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Ori,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_andi(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    if mode == 7 && reg == 4 && size == Size::Byte {
        let imm = read_immediate(ctx, Size::Byte)?;
        return Ok(ctx.make_inst(
            Mnemonic::Andi,
            Some(Size::Byte),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Ccr],
            CpuVariant::M68000,
        ));
    }
    if mode == 7 && reg == 4 && size == Size::Word {
        let imm = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Andi,
            Some(Size::Word),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Sr],
            CpuVariant::M68000,
        ));
    }

    let imm = read_immediate(ctx, size)?;
    let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Andi,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_subi(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let imm = read_immediate(ctx, size)?;
    let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Subi,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_addi(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let imm = read_immediate(ctx, size)?;
    let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Addi,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_eori(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    if mode == 7 && reg == 4 && size == Size::Byte {
        let imm = read_immediate(ctx, Size::Byte)?;
        return Ok(ctx.make_inst(
            Mnemonic::Eori,
            Some(Size::Byte),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Ccr],
            CpuVariant::M68000,
        ));
    }
    if mode == 7 && reg == 4 && size == Size::Word {
        let imm = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Eori,
            Some(Size::Word),
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm)), Operand::Sr],
            CpuVariant::M68000,
        ));
    }

    let imm = read_immediate(ctx, size)?;
    let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Eori,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_cmpi(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let imm = read_immediate(ctx, size)?;
    // PC-relative destinations were added with the 68020
    let allowed = if cpu_supports(ctx, CpuVariant::M68020) {
        EaClass::DATA_ALTERABLE.or(EaClass::PC_RELATIVE)
    } else {
        EaClass::DATA_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    let cpu_required = cpu_for_mode(mode, reg, EaClass::DATA_ALTERABLE);
    Ok(ctx.make_inst(
        Mnemonic::Cmpi,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(imm)),
            Operand::Ea(ea),
        ],
        cpu_required,
    ))
}

fn decode_bit_static(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // BTST/BCHG/BCLR/BSET #imm,<ea>
    let bit_op = (opcode >> 6) & 0x3;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let bit_num = read_immediate(ctx, Size::Byte)?;

    let mnemonic = match bit_op {
        0 => Mnemonic::Btst,
        1 => Mnemonic::Bchg,
        2 => Mnemonic::Bclr,
        3 => Mnemonic::Bset,
        _ => unreachable!(),
    };

    // Bit ops on Dn are longword; on memory they're byte
    let size = if mode == 0 { Size::Long } else { Size::Byte };
    // BTST only reads its operand, so it also accepts PC-relative modes
    let allowed = if mnemonic == Mnemonic::Btst {
        EaClass::DATA_ALTERABLE.or(EaClass::PC_RELATIVE)
    } else {
        EaClass::DATA_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    Ok(ctx.make_inst(
        mnemonic,
        None,
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(bit_num)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_cas(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // CAS Dc,Du,<ea>: 0000_1ss0_11_mmm_rrr, where ss is 01=byte, 10=word, 11=long
    if !cpu_supports(ctx, CpuVariant::M68020) {
        return Ok(make_dc_word(ctx, opcode));
    }
    let size = match (opcode >> 9) & 0x3 {
        1 => Size::Byte,
        2 => Size::Word,
        _ => Size::Long,
    };
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // Extension word: 0000_000u_uu00_0ccc
    let ext = ctx.read_u16()?;
    let compare_reg = (ext & 0x7) as u8;
    let update_reg = ((ext >> 6) & 0x7) as u8;

    let ea = ctx.decode_ea(mode, reg, size, EaClass::MEMORY_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Cas,
        Some(size),
        None,
        vec![
            Operand::Ea(EffectiveAddress::DataDirect(compare_reg)),
            Operand::Ea(EffectiveAddress::DataDirect(update_reg)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68020,
    ))
}

fn decode_cas2(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // CAS2 Dc1:Dc2,Du1:Du2,(Rn1):(Rn2): size is 10=word, 11=long
    if !cpu_supports(ctx, CpuVariant::M68020) {
        return Ok(make_dc_word(ctx, opcode));
    }
    let size = if (opcode & 0x0200) != 0 {
        Size::Long
    } else {
        Size::Word
    };
    // Each extension word: rrrr_000u_uu00_0ccc
    let first = ctx.read_u16()?;
    let second = ctx.read_u16()?;
    if (first | second) & 0x0E38 != 0 {
        return Ok(make_dc_word(ctx, opcode));
    }
    let compare = |ext: u16| (ext & 0x7) as u8;
    let update = |ext: u16| ((ext >> 6) & 0x7) as u8;
    Ok(ctx.make_inst(
        Mnemonic::Cas2,
        Some(size),
        None,
        vec![
            Operand::DataRegisterPair(compare(first), compare(second)),
            Operand::DataRegisterPair(update(first), update(second)),
            Operand::IndirectPair(extension_register(first), extension_register(second)),
        ],
        CpuVariant::M68020,
    ))
}

fn decode_bounds(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // CMP2/CHK2 <ea>,Rn: 0000_0ss0_11_mmm_rrr
    if !cpu_supports(ctx, CpuVariant::M68020) {
        return Ok(make_dc_word(ctx, opcode));
    }
    let size = decode_size_2bit((opcode >> 9) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // Extension word: rrrr_k000_0000_0000, where k is 1 for CHK2
    let ext = ctx.read_u16()?;
    if ext & 0x07FF != 0 {
        return Ok(make_dc_word(ctx, opcode));
    }
    let mnemonic = if ext & 0x0800 != 0 {
        Mnemonic::Chk2
    } else {
        Mnemonic::Cmp2
    };
    let ea = ctx.decode_ea(mode, reg, size, EaClass::CONTROL)?;
    Ok(ctx.make_inst(
        mnemonic,
        Some(size),
        None,
        vec![Operand::Ea(ea), register_operand(extension_register(ext))],
        CpuVariant::M68020,
    ))
}

fn decode_module(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // The module instructions were dropped after the 68020
    if ctx.cpu != CpuVariant::M68020 {
        return Ok(make_dc_word(ctx, opcode));
    }
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // RTM Rn: 0000_0110_1100_rrrr
    if mode <= 1 {
        let register = ctx.decode_ea(mode, reg, Size::Long, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Rtm,
            None,
            None,
            vec![Operand::Ea(register)],
            CpuSet::only(CpuVariant::M68020),
        ));
    }

    // CALLM #<argument bytes>,<ea>
    let count = read_immediate(ctx, Size::Word)?;
    if count > 0xFF {
        return Ok(make_dc_word(ctx, opcode));
    }
    let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL)?;
    Ok(ctx.make_inst(
        Mnemonic::Callm,
        None,
        None,
        vec![
            Operand::Ea(EffectiveAddress::Immediate(count)),
            Operand::Ea(ea),
        ],
        CpuSet::only(CpuVariant::M68020),
    ))
}

fn decode_moves(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // MOVES Rn,<ea> or <ea>,Rn: 0000_1110_ss_mmm_rrr
    if !cpu_supports(ctx, CpuVariant::M68010) {
        return Ok(make_dc_word(ctx, opcode));
    }
    let size = decode_size_2bit((opcode >> 6) & 0x3)?;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // Extension word: rrrr_d000_0000_0000, where d is 1 to store the register
    let ext = ctx.read_u16()?;
    if ext & 0x07FF != 0 {
        return Ok(make_dc_word(ctx, opcode));
    }
    let register = register_operand(extension_register(ext));
    let ea = Operand::Ea(ctx.decode_ea(mode, reg, size, EaClass::MEMORY_ALTERABLE)?);
    let operands = if ext & 0x0800 != 0 {
        vec![register, ea]
    } else {
        vec![ea, register]
    };
    Ok(ctx.make_inst(
        Mnemonic::Moves,
        Some(size),
        None,
        operands,
        CpuVariant::M68010,
    ))
}

fn decode_bit_dynamic(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // BTST/BCHG/BCLR/BSET Dn,<ea>
    let dn = ((opcode >> 9) & 0x7) as u8;
    let bit_op = (opcode >> 6) & 0x3;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    let mnemonic = match bit_op {
        0 => Mnemonic::Btst,
        1 => Mnemonic::Bchg,
        2 => Mnemonic::Bclr,
        3 => Mnemonic::Bset,
        _ => unreachable!(),
    };

    let size = if mode == 0 { Size::Long } else { Size::Byte };
    let allowed = if mnemonic == Mnemonic::Btst {
        EaClass::DATA
    } else {
        EaClass::DATA_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    Ok(ctx.make_inst(
        mnemonic,
        None,
        None,
        vec![
            Operand::Ea(EffectiveAddress::DataDirect(dn)),
            Operand::Ea(ea),
        ],
        CpuVariant::M68000,
    ))
}

fn decode_movep(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let an = (opcode & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x3;
    let disp = read_immediate(ctx, Size::Word)? as i16;
    let size = if (op_mode & 1) != 0 {
        Size::Long
    } else {
        Size::Word
    };

    let (src, dst) = if (op_mode & 2) != 0 {
        // Register to memory
        (
            Operand::Ea(EffectiveAddress::DataDirect(dn)),
            Operand::Ea(EffectiveAddress::AddressDisplacement(an, disp)),
        )
    } else {
        // Memory to register
        (
            Operand::Ea(EffectiveAddress::AddressDisplacement(an, disp)),
            Operand::Ea(EffectiveAddress::DataDirect(dn)),
        )
    };
    Ok(ctx.make_inst(
        Mnemonic::Movep,
        Some(size),
        None,
        vec![src, dst],
        CpuVariant::M68000,
    ))
}

// ─── Groups 1-3: MOVE ────────────────────────────────────────────

fn decode_move(
    ctx: &mut DecodeCtx<'_>,
    opcode: u16,
    size: Size,
) -> Result<Instruction, DecodeError> {
    let src_mode = ((opcode >> 3) & 0x7) as u8;
    let src_reg = (opcode & 0x7) as u8;
    // MOVE destination has register and mode fields REVERSED!
    let dst_reg = ((opcode >> 9) & 0x7) as u8;
    let dst_mode = ((opcode >> 6) & 0x7) as u8;

    // Byte operations cannot touch address registers. Reject MOVEA.B before
    // reading any extension words.
    if size == Size::Byte && dst_mode == 1 {
        return Ok(make_dc_word(ctx, opcode));
    }

    let src_ea = ctx.decode_ea(src_mode, src_reg, size, EaClass::source(size))?;

    // MOVEA: destination is an address register (mode 1)
    if dst_mode == 1 {
        return Ok(ctx.make_inst(
            Mnemonic::Movea,
            Some(size),
            None,
            vec![
                Operand::Ea(src_ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dst_reg)),
            ],
            CpuVariant::M68000,
        ));
    }

    let dst_ea = ctx.decode_ea(dst_mode, dst_reg, size, EaClass::DATA_ALTERABLE)?;
    Ok(ctx.make_inst(
        Mnemonic::Move,
        Some(size),
        None,
        vec![Operand::Ea(src_ea), Operand::Ea(dst_ea)],
        CpuVariant::M68000,
    ))
}

// ─── Group 4: Miscellaneous ──────────────────────────────────────

fn decode_group4(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    // Single-word encodings first
    match opcode {
        0x4E70 => {
            return Ok(ctx.make_inst(Mnemonic::Reset, None, None, vec![], CpuVariant::M68000))
        }
        0x4E71 => return Ok(ctx.make_inst(Mnemonic::Nop, None, None, vec![], CpuVariant::M68000)),
        0x4E73 => return Ok(ctx.make_inst(Mnemonic::Rte, None, None, vec![], CpuVariant::M68000)),
        0x4E75 => return Ok(ctx.make_inst(Mnemonic::Rts, None, None, vec![], CpuVariant::M68000)),
        0x4E76 => {
            return Ok(ctx.make_inst(Mnemonic::Trapv, None, None, vec![], CpuVariant::M68000))
        }
        0x4E77 => return Ok(ctx.make_inst(Mnemonic::Rtr, None, None, vec![], CpuVariant::M68000)),
        0x4AFC => {
            return Ok(ctx.make_inst(Mnemonic::Illegal, None, None, vec![], CpuVariant::M68000))
        }
        _ => {}
    }

    // HALT and PULSE (68060) take the place of TAS with An
    if ctx.cpu == CpuVariant::M68060 && (opcode == 0x4AC8 || opcode == 0x4ACC) {
        let mnemonic = if opcode == 0x4AC8 {
            Mnemonic::Halt
        } else {
            Mnemonic::Pulse
        };
        let cpus = CpuSet::only(CpuVariant::M68060);
        return Ok(ctx.make_inst(mnemonic, None, None, vec![], cpus));
    }

    // RTD #disp (68010+)
    if opcode == 0x4E74 {
        if !cpu_supports(ctx, CpuVariant::M68010) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let disp = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Rtd,
            None,
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(disp))],
            CpuVariant::M68010,
        ));
    }

    // MOVEC Rc,Rn / MOVEC Rn,Rc (68010+)
    if opcode == 0x4E7A || opcode == 0x4E7B {
        return decode_movec(ctx, opcode);
    }

    // STOP #imm
    if opcode == 0x4E72 {
        let imm = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Stop,
            None,
            None,
            vec![Operand::Ea(EffectiveAddress::Immediate(imm))],
            CpuVariant::M68000,
        ));
    }

    // TRAP #vector
    if (opcode & 0xFFF0) == 0x4E40 {
        let vector = (opcode & 0xF) as u8;
        return Ok(ctx.make_inst(
            Mnemonic::Trap,
            None,
            None,
            vec![Operand::TrapVector(vector)],
            CpuVariant::M68000,
        ));
    }

    // LINK.L An,#disp (68020+): 0100_1000_00_001_rrr
    if (opcode & 0xFFF8) == 0x4808 {
        if !cpu_supports(ctx, CpuVariant::M68020) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let an = (opcode & 0x7) as u8;
        let disp = read_immediate(ctx, Size::Long)?;
        return Ok(ctx.make_inst(
            Mnemonic::Link,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(EffectiveAddress::AddressDirect(an)),
                Operand::Ea(EffectiveAddress::Immediate(disp)),
            ],
            CpuVariant::M68020,
        ));
    }

    // LINK.W An,#disp
    if (opcode & 0xFFF8) == 0x4E50 {
        let an = (opcode & 0x7) as u8;
        let disp = read_immediate(ctx, Size::Word)?;
        return Ok(ctx.make_inst(
            Mnemonic::Link,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(EffectiveAddress::AddressDirect(an)),
                Operand::Ea(EffectiveAddress::Immediate(disp)),
            ],
            CpuVariant::M68000,
        ));
    }

    // UNLK An
    if (opcode & 0xFFF8) == 0x4E58 {
        let an = (opcode & 0x7) as u8;
        return Ok(ctx.make_inst(
            Mnemonic::Unlk,
            None,
            None,
            vec![Operand::Ea(EffectiveAddress::AddressDirect(an))],
            CpuVariant::M68000,
        ));
    }

    // MOVE An,USP / MOVE USP,An
    if (opcode & 0xFFF0) == 0x4E60 {
        let an = (opcode & 0x7) as u8;
        let dir = (opcode >> 3) & 1;
        if dir == 0 {
            return Ok(ctx.make_inst(
                Mnemonic::MoveUsp,
                None,
                None,
                vec![
                    Operand::Ea(EffectiveAddress::AddressDirect(an)),
                    Operand::Usp,
                ],
                CpuVariant::M68000,
            ));
        } else {
            return Ok(ctx.make_inst(
                Mnemonic::MoveUsp,
                None,
                None,
                vec![
                    Operand::Usp,
                    Operand::Ea(EffectiveAddress::AddressDirect(an)),
                ],
                CpuVariant::M68000,
            ));
        }
    }

    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // SWAP Dn
    if (opcode & 0xFFF8) == 0x4840 {
        return Ok(ctx.make_inst(
            Mnemonic::Swap,
            Some(Size::Word),
            None,
            vec![Operand::Ea(EffectiveAddress::DataDirect(reg))],
            CpuVariant::M68000,
        ));
    }

    // BKPT #n (68010+)
    if (opcode & 0xFFF8) == 0x4848 {
        if !cpu_supports(ctx, CpuVariant::M68010) {
            return Ok(make_dc_word(ctx, opcode));
        }
        return Ok(ctx.make_inst(
            Mnemonic::Bkpt,
            None,
            None,
            vec![Operand::TrapVector(reg)],
            CpuVariant::M68010,
        ));
    }

    // PEA <ea>
    if (opcode & 0xFFC0) == 0x4840 && mode != 0 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL)?;
        return Ok(ctx.make_inst(
            Mnemonic::Pea,
            Some(Size::Long),
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // EXTB.L Dn (68020+) — byte-to-long sign extend: 0100_1000_11_000_rrr
    if (opcode & 0xFFF8) == 0x49C0 {
        if !cpu_supports(ctx, CpuVariant::M68020) {
            return Ok(make_dc_word(ctx, opcode));
        }
        return Ok(ctx.make_inst(
            Mnemonic::Extb,
            Some(Size::Long),
            None,
            vec![Operand::Ea(EffectiveAddress::DataDirect(reg))],
            CpuVariant::M68020,
        ));
    }

    // EXT.W Dn or EXT.L Dn
    if (opcode & 0xFFB8) == 0x4880 {
        let size = if (opcode & 0x0040) != 0 {
            Size::Long
        } else {
            Size::Word
        };
        return Ok(ctx.make_inst(
            Mnemonic::Ext,
            Some(size),
            None,
            vec![Operand::Ea(EffectiveAddress::DataDirect(reg))],
            CpuVariant::M68000,
        ));
    }

    // MOVEM
    if (opcode & 0xFB80) == 0x4880 {
        return decode_movem(ctx, opcode);
    }

    // LEA <ea>,An
    if (opcode & 0xF1C0) == 0x41C0 {
        let an = ((opcode >> 9) & 0x7) as u8;
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL)?;
        return Ok(ctx.make_inst(
            Mnemonic::Lea,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(an)),
            ],
            CpuVariant::M68000,
        ));
    }

    // CHK.W <ea>,Dn and CHK.L <ea>,Dn (68020+)
    if (opcode & 0xF140) == 0x4100 {
        let (size, cpu_required) = if (opcode & 0x0080) != 0 {
            (Size::Word, CpuVariant::M68000)
        } else {
            (Size::Long, CpuVariant::M68020)
        };
        if !cpu_supports(ctx, cpu_required) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let dn = ((opcode >> 9) & 0x7) as u8;
        let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::Chk,
            Some(size),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            cpu_required,
        ));
    }

    // MULU.L, MULS.L, DIVU.L, DIVS.L, DIVUL.L, DIVSL.L (68020+)
    if (opcode & 0xFF80) == 0x4C00 {
        return decode_long_mul_div(ctx, opcode);
    }

    // JMP / JSR
    if (opcode & 0xFFC0) == 0x4EC0 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL)?;
        return Ok(ctx.make_inst(
            Mnemonic::Jmp,
            None,
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }
    if (opcode & 0xFFC0) == 0x4E80 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::CONTROL)?;
        return Ok(ctx.make_inst(
            Mnemonic::Jsr,
            None,
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // NBCD <ea>
    if (opcode & 0xFFC0) == 0x4800 {
        let ea = ctx.decode_ea(mode, reg, Size::Byte, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::Nbcd,
            Some(Size::Byte),
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // TAS <ea>
    if (opcode & 0xFFC0) == 0x4AC0 {
        let ea = ctx.decode_ea(mode, reg, Size::Byte, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::Tas,
            Some(Size::Byte),
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // MOVE from SR: 0100_0000_11_mmmrrr
    if (opcode & 0xFFC0) == 0x40C0 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::MoveFromSr,
            Some(Size::Word),
            None,
            vec![Operand::Sr, Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // MOVE from CCR (68010+): 0100_0010_11_mmmrrr
    if (opcode & 0xFFC0) == 0x42C0 {
        if !cpu_supports(ctx, CpuVariant::M68010) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::MoveFromCcr,
            Some(Size::Word),
            None,
            vec![Operand::Ccr, Operand::Ea(ea)],
            CpuVariant::M68010,
        ));
    }

    // MOVE to CCR: 0100_0100_11_mmmrrr
    if (opcode & 0xFFC0) == 0x44C0 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::MoveToCcr,
            None,
            None,
            vec![Operand::Ea(ea), Operand::Ccr],
            CpuVariant::M68000,
        ));
    }

    // MOVE to SR: 0100_0110_11_mmmrrr
    if (opcode & 0xFFC0) == 0x46C0 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::MoveToSr,
            Some(Size::Word),
            None,
            vec![Operand::Ea(ea), Operand::Sr],
            CpuVariant::M68000,
        ));
    }

    // NEG, NEGX, NOT, CLR, TST: 0100_ooo_ss_mmmrrr
    let sub_op = (opcode >> 9) & 0x7;
    let size_bits = (opcode >> 6) & 0x3;
    if size_bits != 3 && (opcode & 0x0100) == 0 {
        if let Ok(size) = decode_size_2bit(size_bits) {
            let mnemonic = match sub_op {
                0 => Mnemonic::Negx,
                1 => Mnemonic::Clr,
                2 => Mnemonic::Neg,
                3 => Mnemonic::Not,
                5 => Mnemonic::Tst,
                _ => return Ok(make_dc_word(ctx, opcode)),
            };
            // TST gained every read-only mode with the 68020, and An for .w/.l
            let allowed = if mnemonic == Mnemonic::Tst && cpu_supports(ctx, CpuVariant::M68020) {
                EaClass::source(size)
            } else {
                EaClass::DATA_ALTERABLE
            };
            let ea = ctx.decode_ea(mode, reg, size, allowed)?;
            return Ok(ctx.make_inst(
                mnemonic,
                Some(size),
                None,
                vec![Operand::Ea(ea)],
                cpu_for_mode(mode, reg, EaClass::DATA_ALTERABLE),
            ));
        }
    }

    Ok(make_dc_word(ctx, opcode))
}

fn decode_movec(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    if !cpu_supports(ctx, CpuVariant::M68010) {
        return Ok(make_dc_word(ctx, opcode));
    }
    // Extension word: rrrr_cccc_cccc_cccc
    let ext = ctx.read_u16()?;
    let control = match ControlRegister::from_bits(ext & 0x0FFF) {
        Some(control) if control.cpus().contains(ctx.cpu) => control,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let register = register_operand(extension_register(ext));
    let control_operand = Operand::ControlRegister(control);
    let operands = if (opcode & 1) == 0 {
        vec![control_operand, register]
    } else {
        vec![register, control_operand]
    };
    Ok(ctx.make_inst(
        Mnemonic::Movec,
        Some(Size::Long),
        None,
        operands,
        control.cpus(),
    ))
}

fn decode_long_mul_div(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    if !cpu_supports(ctx, CpuVariant::M68020) {
        return Ok(make_dc_word(ctx, opcode));
    }
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let is_divide = (opcode & 0x0040) != 0;

    // Extension word: 0lll_sq00_0000_0hhh, where l is the low half or
    // quotient, h the high half or remainder, s is signed, and q means that
    // the product or dividend has 64 bits
    let ext = ctx.read_u16()?;
    let low = ((ext >> 12) & 0x7) as u8;
    let high = (ext & 0x7) as u8;
    let is_signed = (ext & 0x0800) != 0;
    let is_quad = (ext & 0x0400) != 0;
    if ext & 0x83F8 != 0 {
        return Ok(make_dc_word(ctx, opcode));
    }

    // A 32-bit divide gives a remainder only if that is another register
    let has_remainder = is_divide && !is_quad && high != low;
    let mnemonic = match (is_divide, has_remainder, is_signed) {
        (false, _, false) => Mnemonic::Mulu,
        (false, _, true) => Mnemonic::Muls,
        (true, false, false) => Mnemonic::Divu,
        (true, false, true) => Mnemonic::Divs,
        (true, true, false) => Mnemonic::Divul,
        (true, true, true) => Mnemonic::Divsl,
    };
    let destination = if is_quad || has_remainder {
        Operand::DataRegisterPair(high, low)
    } else {
        Operand::Ea(EffectiveAddress::DataDirect(low))
    };
    let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::DATA)?;
    Ok(ctx.make_inst(
        mnemonic,
        Some(Size::Long),
        None,
        vec![Operand::Ea(ea), destination],
        CpuVariant::M68020,
    ))
}

fn decode_movem(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size = if (opcode & 0x0040) != 0 {
        Size::Long
    } else {
        Size::Word
    };
    let direction = (opcode >> 10) & 1; // 0 = reg-to-mem, 1 = mem-to-reg
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    let register_mask = ctx.read_u16()?;
    let allowed = if direction == 0 {
        EaClass::CONTROL_ALTERABLE.or(EaClass::PREDECREMENT)
    } else {
        EaClass::CONTROL.or(EaClass::POSTINCREMENT)
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;

    if direction == 0 {
        Ok(ctx.make_inst(
            Mnemonic::Movem,
            Some(size),
            None,
            vec![Operand::RegisterList(register_mask), Operand::Ea(ea)],
            CpuVariant::M68000,
        ))
    } else {
        Ok(ctx.make_inst(
            Mnemonic::Movem,
            Some(size),
            None,
            vec![Operand::Ea(ea), Operand::RegisterList(register_mask)],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group 5: ADDQ / SUBQ / Scc / DBcc ──────────────────────────

fn decode_group5(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size_bits = (opcode >> 6) & 0x3;

    if size_bits == 3 {
        // Scc / DBcc
        let condition = Condition::from_bits(((opcode >> 8) & 0xF) as u8);
        let mode = ((opcode >> 3) & 0x7) as u8;
        let reg = (opcode & 0x7) as u8;

        if mode == 1 {
            // DBcc Dn,<displacement>
            let disp = ctx.read_u16()? as i16;
            return Ok(ctx.make_inst(
                Mnemonic::Dbcc,
                Some(Size::Word),
                Some(condition),
                vec![
                    Operand::Ea(EffectiveAddress::DataDirect(reg)),
                    Operand::Displacement16(disp),
                ],
                CpuVariant::M68000,
            ));
        }

        // TRAPcc (68020+): 0101_cccc_11_111_xxx where xxx = 010 (word), 011 (long), 100 (none)
        if mode == 7 && (reg == 2 || reg == 3 || reg == 4) {
            if !cpu_supports(ctx, CpuVariant::M68020) {
                return Ok(make_dc_word(ctx, opcode));
            }

            let (size, operands) = match reg {
                2 => {
                    // TRAPcc.W #imm
                    let imm = read_immediate(ctx, Size::Word)?;
                    let operand = Operand::Ea(EffectiveAddress::Immediate(imm));
                    (Some(Size::Word), vec![operand])
                }
                3 => {
                    // TRAPcc.L #imm
                    let imm = read_immediate(ctx, Size::Long)?;
                    let operand = Operand::Ea(EffectiveAddress::Immediate(imm));
                    (Some(Size::Long), vec![operand])
                }
                4 => {
                    // TRAPcc (no operand)
                    (None, vec![])
                }
                _ => unreachable!(),
            };

            return Ok(ctx.make_inst(
                Mnemonic::Trapcc,
                size,
                Some(condition),
                operands,
                CpuVariant::M68020,
            ));
        }

        // Scc <ea>
        let ea = ctx.decode_ea(mode, reg, Size::Byte, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::Scc,
            Some(Size::Byte),
            Some(condition),
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // ADDQ / SUBQ
    let size = decode_size_2bit(size_bits)?;
    let mut quick_val = ((opcode >> 9) & 0x7) as u8;
    if quick_val == 0 {
        quick_val = 8;
    }
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;
    let allowed = if size == Size::Byte {
        EaClass::DATA_ALTERABLE
    } else {
        EaClass::ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;

    let mnemonic = if (opcode & 0x0100) == 0 {
        Mnemonic::Addq
    } else {
        Mnemonic::Subq
    };

    Ok(ctx.make_inst(
        mnemonic,
        Some(size),
        None,
        vec![Operand::QuickImmediate(quick_val), Operand::Ea(ea)],
        CpuVariant::M68000,
    ))
}

// ─── Group 6: Bcc / BRA / BSR ────────────────────────────────────

fn decode_group6(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let cond_bits = ((opcode >> 8) & 0xF) as u8;
    let disp8 = (opcode & 0xFF) as i8;

    let (mnemonic, condition) = match cond_bits {
        0 => (Mnemonic::Bra, None),
        1 => (Mnemonic::Bsr, None),
        _ => (Mnemonic::Bcc, Some(Condition::from_bits(cond_bits))),
    };

    if disp8 == 0 {
        // 16-bit displacement follows
        let disp16 = ctx.read_u16()? as i16;
        Ok(ctx.make_inst(
            mnemonic,
            Some(Size::Word),
            condition,
            vec![Operand::Displacement16(disp16)],
            CpuVariant::M68000,
        ))
    } else if disp8 == -1 {
        // disp8 == 0xFF means 32-bit displacement follows (68020+)
        if !cpu_supports(ctx, CpuVariant::M68020) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let disp32 = ctx.read_u32()? as i32;
        Ok(ctx.make_inst(
            mnemonic,
            Some(Size::Long),
            condition,
            vec![Operand::Displacement32(disp32)],
            CpuVariant::M68020,
        ))
    } else {
        // 8-bit displacement in the opcode word
        Ok(ctx.make_inst(
            mnemonic,
            Some(Size::Byte),
            condition,
            vec![Operand::Displacement8(disp8)],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group 7: MOVEQ ─────────────────────────────────────────────

fn decode_moveq(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    if (opcode & 0x0100) != 0 {
        return Ok(make_dc_word(ctx, opcode));
    }
    let dn = ((opcode >> 9) & 0x7) as u8;
    let data = (opcode & 0xFF) as i8;
    Ok(ctx.make_inst(
        Mnemonic::Moveq,
        Some(Size::Long),
        None,
        vec![
            Operand::MoveqImmediate(data),
            Operand::Ea(EffectiveAddress::DataDirect(dn)),
        ],
        CpuVariant::M68000,
    ))
}

// ─── Group 8: OR / DIVU / DIVS / SBCD ───────────────────────────

fn decode_group8(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x7;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // SBCD
    if op_mode == 4 && mode <= 1 {
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Sbcd,
            Some(Size::Byte),
            None,
            vec![src, dst],
            CpuVariant::M68000,
        ));
    }

    // PACK (68020+): 1000_dn__101_mmm_rrr + extension word
    if op_mode == 5 && (mode == 0 || mode == 1) {
        if !cpu_supports(ctx, CpuVariant::M68020) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let adjustment = read_immediate(ctx, Size::Word)?;
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Pack,
            Some(Size::Word),
            None,
            vec![
                src,
                dst,
                Operand::Ea(EffectiveAddress::Immediate(adjustment)),
            ],
            CpuVariant::M68020,
        ));
    }

    // UNPK (68020+): 1000_dn__110_mmm_rrr + extension word
    if op_mode == 6 && (mode == 0 || mode == 1) {
        if !cpu_supports(ctx, CpuVariant::M68020) {
            return Ok(make_dc_word(ctx, opcode));
        }
        let adjustment = read_immediate(ctx, Size::Word)?;
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Unpk,
            Some(Size::Word),
            None,
            vec![
                src,
                dst,
                Operand::Ea(EffectiveAddress::Immediate(adjustment)),
            ],
            CpuVariant::M68020,
        ));
    }

    // DIVU <ea>,Dn
    if op_mode == 3 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::Divu,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // DIVS <ea>,Dn
    if op_mode == 7 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::Divs,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // OR <ea>,Dn / OR Dn,<ea>
    let size = match op_mode & 0x3 {
        0 => Size::Byte,
        1 => Size::Word,
        2 => Size::Long,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let direction = (op_mode >> 2) & 1;
    let allowed = if direction == 0 {
        EaClass::DATA
    } else {
        EaClass::MEMORY_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    if direction == 0 {
        Ok(ctx.make_inst(
            Mnemonic::Or,
            Some(size),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ))
    } else {
        Ok(ctx.make_inst(
            Mnemonic::Or,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
            ],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group 9: SUB / SUBA / SUBX ─────────────────────────────────

fn decode_group9(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x7;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // SUBX
    if matches!(op_mode, 4..=6) && (mode == 0 || mode == 1) {
        let size = match op_mode {
            4 => Size::Byte,
            5 => Size::Word,
            6 => Size::Long,
            _ => unreachable!(),
        };
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Subx,
            Some(size),
            None,
            vec![src, dst],
            CpuVariant::M68000,
        ));
    }

    // SUBA <ea>,An
    if op_mode == 3 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Suba,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }
    if op_mode == 7 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Suba,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // SUB <ea>,Dn / SUB Dn,<ea>
    let size = match op_mode & 0x3 {
        0 => Size::Byte,
        1 => Size::Word,
        2 => Size::Long,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let direction = (op_mode >> 2) & 1;
    let allowed = if direction == 0 {
        EaClass::source(size)
    } else {
        EaClass::MEMORY_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    if direction == 0 {
        Ok(ctx.make_inst(
            Mnemonic::Sub,
            Some(size),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ))
    } else {
        Ok(ctx.make_inst(
            Mnemonic::Sub,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
            ],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group B: CMP / CMPA / CMPM / EOR ───────────────────────────

fn decode_group_b(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x7;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // CMPA
    if op_mode == 3 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Cmpa,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }
    if op_mode == 7 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Cmpa,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // CMPM (An)+,(An)+
    if matches!(op_mode, 4..=6) && mode == 1 {
        let size = match op_mode {
            4 => Size::Byte,
            5 => Size::Word,
            6 => Size::Long,
            _ => unreachable!(),
        };
        return Ok(ctx.make_inst(
            Mnemonic::Cmpm,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::AddressPostIncrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPostIncrement(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // EOR Dn,<ea>
    if matches!(op_mode, 4..=6) {
        let size = match op_mode {
            4 => Size::Byte,
            5 => Size::Word,
            6 => Size::Long,
            _ => unreachable!(),
        };
        let ea = ctx.decode_ea(mode, reg, size, EaClass::DATA_ALTERABLE)?;
        return Ok(ctx.make_inst(
            Mnemonic::Eor,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
            ],
            CpuVariant::M68000,
        ));
    }

    // CMP <ea>,Dn
    let size = match op_mode & 0x3 {
        0 => Size::Byte,
        1 => Size::Word,
        2 => Size::Long,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let ea = ctx.decode_ea(mode, reg, size, EaClass::source(size))?;
    Ok(ctx.make_inst(
        Mnemonic::Cmp,
        Some(size),
        None,
        vec![
            Operand::Ea(ea),
            Operand::Ea(EffectiveAddress::DataDirect(dn)),
        ],
        CpuVariant::M68000,
    ))
}

// ─── Group C: AND / MULU / MULS / ABCD / EXG ────────────────────

fn decode_group_c(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x7;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // ABCD
    if op_mode == 4 && mode <= 1 {
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Abcd,
            Some(Size::Byte),
            None,
            vec![src, dst],
            CpuVariant::M68000,
        ));
    }

    // EXG
    if op_mode == 5 && mode == 0 {
        // EXG Dx,Dy
        return Ok(ctx.make_inst(
            Mnemonic::Exg,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
            ],
            CpuVariant::M68000,
        ));
    }
    if op_mode == 5 && mode == 1 {
        // EXG Ax,Ay
        return Ok(ctx.make_inst(
            Mnemonic::Exg,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
                Operand::Ea(EffectiveAddress::AddressDirect(reg)),
            ],
            CpuVariant::M68000,
        ));
    }
    if op_mode == 6 && mode == 1 {
        // EXG Dx,Ay
        return Ok(ctx.make_inst(
            Mnemonic::Exg,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(EffectiveAddress::AddressDirect(reg)),
            ],
            CpuVariant::M68000,
        ));
    }

    // MULU <ea>,Dn
    if op_mode == 3 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::Mulu,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // MULS <ea>,Dn
    if op_mode == 7 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::DATA)?;
        return Ok(ctx.make_inst(
            Mnemonic::Muls,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // AND <ea>,Dn / AND Dn,<ea>
    let size = match op_mode & 0x3 {
        0 => Size::Byte,
        1 => Size::Word,
        2 => Size::Long,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let direction = (op_mode >> 2) & 1;
    let allowed = if direction == 0 {
        EaClass::DATA
    } else {
        EaClass::MEMORY_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    if direction == 0 {
        Ok(ctx.make_inst(
            Mnemonic::And,
            Some(size),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ))
    } else {
        Ok(ctx.make_inst(
            Mnemonic::And,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
            ],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group D: ADD / ADDA / ADDX ─────────────────────────────────

fn decode_group_d(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let dn = ((opcode >> 9) & 0x7) as u8;
    let op_mode = (opcode >> 6) & 0x7;
    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // ADDX
    if matches!(op_mode, 4..=6) && (mode == 0 || mode == 1) {
        let size = match op_mode {
            4 => Size::Byte,
            5 => Size::Word,
            6 => Size::Long,
            _ => unreachable!(),
        };
        let (src, dst) = if mode == 0 {
            (
                Operand::Ea(EffectiveAddress::DataDirect(reg)),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            )
        } else {
            (
                Operand::Ea(EffectiveAddress::AddressPreDecrement(reg)),
                Operand::Ea(EffectiveAddress::AddressPreDecrement(dn)),
            )
        };
        return Ok(ctx.make_inst(
            Mnemonic::Addx,
            Some(size),
            None,
            vec![src, dst],
            CpuVariant::M68000,
        ));
    }

    // ADDA
    if op_mode == 3 {
        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Adda,
            Some(Size::Word),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }
    if op_mode == 7 {
        let ea = ctx.decode_ea(mode, reg, Size::Long, EaClass::ANY)?;
        return Ok(ctx.make_inst(
            Mnemonic::Adda,
            Some(Size::Long),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::AddressDirect(dn)),
            ],
            CpuVariant::M68000,
        ));
    }

    // ADD <ea>,Dn / ADD Dn,<ea>
    let size = match op_mode & 0x3 {
        0 => Size::Byte,
        1 => Size::Word,
        2 => Size::Long,
        _ => return Ok(make_dc_word(ctx, opcode)),
    };
    let direction = (op_mode >> 2) & 1;
    let allowed = if direction == 0 {
        EaClass::source(size)
    } else {
        EaClass::MEMORY_ALTERABLE
    };
    let ea = ctx.decode_ea(mode, reg, size, allowed)?;
    if direction == 0 {
        Ok(ctx.make_inst(
            Mnemonic::Add,
            Some(size),
            None,
            vec![
                Operand::Ea(ea),
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ],
            CpuVariant::M68000,
        ))
    } else {
        Ok(ctx.make_inst(
            Mnemonic::Add,
            Some(size),
            None,
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
            ],
            CpuVariant::M68000,
        ))
    }
}

// ─── Group E: Shifts / Rotates ───────────────────────────────────

fn decode_group_e(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    let size_bits = (opcode >> 6) & 0x3;

    if size_bits == 3 {
        // Bit field instructions (68020+): bit 11 set (opcode & 0x0800 != 0)
        // Memory shift/rotate: bit 11 clear
        if (opcode & 0x0800) != 0 {
            return decode_bitfield(ctx, opcode);
        }

        // Memory shift/rotate (word-size, shift by 1)
        let mode = ((opcode >> 3) & 0x7) as u8;
        let reg = (opcode & 0x7) as u8;
        let shift_type = (opcode >> 9) & 0x3;
        let direction = (opcode >> 8) & 1;

        let mnemonic = match (shift_type, direction) {
            (0, 0) => Mnemonic::Asr,
            (0, 1) => Mnemonic::Asl,
            (1, 0) => Mnemonic::Lsr,
            (1, 1) => Mnemonic::Lsl,
            (2, 0) => Mnemonic::Roxr,
            (2, 1) => Mnemonic::Roxl,
            (3, 0) => Mnemonic::Ror,
            (3, 1) => Mnemonic::Rol,
            _ => unreachable!(),
        };

        let ea = ctx.decode_ea(mode, reg, Size::Word, EaClass::MEMORY_ALTERABLE)?;
        return Ok(ctx.make_inst(
            mnemonic,
            Some(Size::Word),
            None,
            vec![Operand::Ea(ea)],
            CpuVariant::M68000,
        ));
    }

    // Register shift/rotate
    let size = decode_size_2bit(size_bits)?;
    let count_or_reg = ((opcode >> 9) & 0x7) as u8;
    let direction = (opcode >> 8) & 1;
    let ir = (opcode >> 5) & 1; // 0 = immediate count, 1 = register count
    let shift_type = (opcode >> 3) & 0x3;
    let reg = (opcode & 0x7) as u8;

    let mnemonic = match (shift_type, direction) {
        (0, 0) => Mnemonic::Asr,
        (0, 1) => Mnemonic::Asl,
        (1, 0) => Mnemonic::Lsr,
        (1, 1) => Mnemonic::Lsl,
        (2, 0) => Mnemonic::Roxr,
        (2, 1) => Mnemonic::Roxl,
        (3, 0) => Mnemonic::Ror,
        (3, 1) => Mnemonic::Rol,
        _ => unreachable!(),
    };

    let count_operand = if ir == 0 {
        let mut count = count_or_reg;
        if count == 0 {
            count = 8;
        }
        Operand::QuickImmediate(count)
    } else {
        Operand::Ea(EffectiveAddress::DataDirect(count_or_reg))
    };

    Ok(ctx.make_inst(
        mnemonic,
        Some(size),
        None,
        vec![
            count_operand,
            Operand::Ea(EffectiveAddress::DataDirect(reg)),
        ],
        CpuVariant::M68000,
    ))
}

// ─── Bit Field Instructions (68020+) ────────────────────────────

fn decode_bitfield(ctx: &mut DecodeCtx<'_>, opcode: u16) -> Result<Instruction, DecodeError> {
    if !cpu_supports(ctx, CpuVariant::M68020) {
        return Ok(make_dc_word(ctx, opcode));
    }

    let mode = ((opcode >> 3) & 0x7) as u8;
    let reg = (opcode & 0x7) as u8;

    // Bits 11-9 + bit 8 determine the instruction
    let bf_type = (opcode >> 8) & 0xF;
    let mnemonic = match bf_type {
        0x8 => Mnemonic::Bftst,  // 1000
        0x9 => Mnemonic::Bfextu, // 1001
        0xA => Mnemonic::Bfchg,  // 1010
        0xB => Mnemonic::Bfexts, // 1011
        0xC => Mnemonic::Bfclr,  // 1100
        0xD => Mnemonic::Bfffo,  // 1101
        0xE => Mnemonic::Bfset,  // 1110
        0xF => Mnemonic::Bfins,  // 1111
        _ => return Ok(make_dc_word(ctx, opcode)),
    };

    // Read extension word
    let ext = ctx.read_u16()?;

    // Parse offset: bit 11 = Do (0=immediate, 1=register)
    let offset = if (ext & 0x0800) != 0 {
        BitFieldParam::Register(((ext >> 6) & 0x7) as u8)
    } else {
        BitFieldParam::Immediate(((ext >> 6) & 0x1F) as u8)
    };

    // Parse width: bit 5 = Dw (0=immediate, 1=register)
    let width = if (ext & 0x0020) != 0 {
        BitFieldParam::Register((ext & 0x7) as u8)
    } else {
        // A width field of 0 means 32
        BitFieldParam::Immediate(match (ext & 0x1F) as u8 {
            0 => 32,
            n => n,
        })
    };

    let bf_operand = Operand::BitField { offset, width };

    // Decode the EA operand
    let allowed = match mnemonic {
        // These only read the field, so PC-relative operands are allowed
        Mnemonic::Bftst | Mnemonic::Bfextu | Mnemonic::Bfexts | Mnemonic::Bfffo => {
            EaClass::CONTROL.or(EaClass::DATA_REGISTER)
        }
        _ => EaClass::CONTROL_ALTERABLE.or(EaClass::DATA_REGISTER),
    };
    let ea = ctx.decode_ea(mode, reg, Size::Long, allowed)?;
    let cpu_required = std::cmp::max(CpuVariant::M68020, ea.min_cpu());

    // Build operand list based on instruction type
    let operands = match mnemonic {
        // Single-operand: ea{offset:width}
        Mnemonic::Bftst | Mnemonic::Bfchg | Mnemonic::Bfclr | Mnemonic::Bfset => {
            vec![Operand::Ea(ea), bf_operand]
        }
        // BFINS: Dn,ea{offset:width} (source register)
        Mnemonic::Bfins => {
            let dn = ((ext >> 12) & 0x7) as u8;
            vec![
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
                Operand::Ea(ea),
                bf_operand,
            ]
        }
        // BFEXTU, BFEXTS, BFFFO: ea{offset:width},Dn (destination register)
        _ => {
            let dn = ((ext >> 12) & 0x7) as u8;
            vec![
                Operand::Ea(ea),
                bf_operand,
                Operand::Ea(EffectiveAddress::DataDirect(dn)),
            ]
        }
    };

    Ok(ctx.make_inst(mnemonic, None, None, operands, cpu_required))
}

// ─── Helpers ─────────────────────────────────────────────────────

fn decode_size_2bit(bits: u16) -> Result<Size, DecodeError> {
    match bits {
        0 => Ok(Size::Byte),
        1 => Ok(Size::Word),
        2 => Ok(Size::Long),
        _ => Err(DecodeError::UnknownOpcode {
            address: 0,
            opcode: 0,
        }),
    }
}

/// The register named by the top four bits of an extension word.
pub(super) fn extension_register(ext: u16) -> IndexRegister {
    let number = ((ext >> 12) & 0x7) as u8;
    if ext & 0x8000 != 0 {
        IndexRegister::Address(number)
    } else {
        IndexRegister::Data(number)
    }
}

pub(super) fn register_operand(register: IndexRegister) -> Operand {
    Operand::Ea(match register {
        IndexRegister::Data(n) => EffectiveAddress::DataDirect(n),
        IndexRegister::Address(n) => EffectiveAddress::AddressDirect(n),
    })
}

/// The CPU needed by an instruction that took only the modes in `original`
/// until the 68020 added more.
fn cpu_for_mode(mode: u8, reg: u8, original: EaClass) -> CpuVariant {
    if original.contains(mode, reg) {
        CpuVariant::M68000
    } else {
        CpuVariant::M68020
    }
}

/// Read an immediate or a displacement, and record where it is, so that a
/// relocation there belongs to the operand.
pub(super) fn read_immediate(ctx: &mut DecodeCtx<'_>, size: Size) -> Result<u32, DecodeError> {
    ctx.extension_starts.push(ctx.bytes_consumed());
    match size {
        Size::Byte => {
            let w = ctx.read_u16()?;
            Ok((w & 0xFF) as u32)
        }
        Size::Word => Ok(ctx.read_u16()? as u32),
        _ => ctx.read_u32(),
    }
}

/// Emit just the opcode word as data.
///
/// Any extension words already read are left for the caller to decode next,
/// so no bytes disappear from the listing.
pub(super) fn make_dc_word(ctx: &DecodeCtx<'_>, opcode: u16) -> Instruction {
    Instruction {
        address: ctx.address(),
        size_bytes: 2,
        raw_bytes: opcode.to_be_bytes().to_vec(),
        mnemonic: Mnemonic::Dc,
        size: Some(Size::Word),
        condition: None,
        operands: vec![Operand::Ea(EffectiveAddress::Immediate(opcode as u32))],
        extension_offsets: vec![None],
        cpus: CpuVariant::M68000.into(),
    }
}

/// Returns true if the configured CPU supports the given variant.
fn cpu_supports(ctx: &DecodeCtx<'_>, required: CpuVariant) -> bool {
    ctx.cpu >= required
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Instruction {
        decode_instruction(bytes, 0, 0, CpuVariant::M68020).unwrap()
    }

    fn decode_with_cpu(bytes: &[u8], cpu: CpuVariant) -> Instruction {
        decode_instruction(bytes, 0, 0, cpu).unwrap()
    }

    #[test]
    fn extension_word_positions() {
        let offsets = |words: &[u16]| {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
            let inst = decode(&bytes);
            assert_eq!(inst.size_bytes as usize, bytes.len());
            inst.extension_offsets
        };
        // move.l $1.l,$2.l
        assert_eq!(offsets(&[0x23F9, 0, 1, 0, 2]), [Some(2), Some(6)]);
        // move.l #1,(4,a0) and move.l d0,(4,a0)
        assert_eq!(offsets(&[0x217C, 0, 1, 4]), [Some(2), Some(6)]);
        assert_eq!(offsets(&[0x2140, 4]), [None, Some(2)]);
        // cmpi.l #1,(4,pc) and addi.w #1,d0
        assert_eq!(offsets(&[0x0CBA, 0, 1, 4]), [Some(2), Some(6)]);
        assert_eq!(offsets(&[0x0640, 1]), [Some(2), None]);
        // btst #1,(4,pc) and btst #1,(a0)
        assert_eq!(offsets(&[0x083A, 1, 4]), [Some(2), Some(4)]);
        assert_eq!(offsets(&[0x0810, 1]), [Some(2), None]);
        // movep.w (4,a0),d0 and movep.w d0,(4,a0)
        assert_eq!(offsets(&[0x0108, 4]), [Some(2), None]);
        assert_eq!(offsets(&[0x0188, 4]), [None, Some(2)]);
        // link.w a5,#-4, rtd #4, stop #$2000 and pack d0,d1,#1
        assert_eq!(offsets(&[0x4E55, 0xFFFC]), [None, Some(2)]);
        assert_eq!(offsets(&[0x4E74, 4]), [Some(2)]);
        assert_eq!(offsets(&[0x4E72, 0x2000]), [Some(2)]);
        assert_eq!(offsets(&[0x8340, 1]), [None, None, Some(2)]);
        // movem.l (4,pc),d0 and bfextu (4,pc){0:8},d1
        assert_eq!(offsets(&[0x4CFA, 1, 4]), [Some(4), None]);
        assert_eq!(offsets(&[0xE9FA, 0x1008, 4]), [Some(4), None, None]);
        // link.l a0,#4 and trapt.l #4
        assert_eq!(offsets(&[0x4808, 0, 4]), [None, Some(2)]);
        assert_eq!(offsets(&[0x50FB, 0, 4]), [Some(2)]);
    }

    #[test]
    fn decode_nop() {
        let inst = decode(&[0x4E, 0x71]);
        assert_eq!(inst.mnemonic, Mnemonic::Nop);
        assert_eq!(inst.size_bytes, 2);
    }

    #[test]
    fn decode_rts() {
        let inst = decode(&[0x4E, 0x75]);
        assert_eq!(inst.mnemonic, Mnemonic::Rts);
        assert_eq!(inst.size_bytes, 2);
    }

    #[test]
    fn decode_rte() {
        let inst = decode(&[0x4E, 0x73]);
        assert_eq!(inst.mnemonic, Mnemonic::Rte);
    }

    #[test]
    fn decode_moveq_positive() {
        let inst = decode(&[0x70, 0x2A]);
        assert_eq!(inst.mnemonic, Mnemonic::Moveq);
        assert_eq!(inst.operands[0], Operand::MoveqImmediate(42));
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::DataDirect(0))
        );
    }

    #[test]
    fn decode_moveq_negative() {
        // MOVEQ #-1,D3 = 0x76FF
        let inst = decode(&[0x76, 0xFF]);
        assert_eq!(inst.mnemonic, Mnemonic::Moveq);
        assert_eq!(inst.operands[0], Operand::MoveqImmediate(-1));
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::DataDirect(3))
        );
    }

    #[test]
    fn decode_move_d0_d1() {
        // MOVE.L D0,D1 = 0x2200
        let inst = decode(&[0x22, 0x00]);
        assert_eq!(inst.mnemonic, Mnemonic::Move);
        assert_eq!(inst.size, Some(Size::Long));
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::DataDirect(0))
        );
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::DataDirect(1))
        );
    }

    #[test]
    fn decode_movea() {
        // MOVEA.L D0,A0 = 0x2040
        let inst = decode(&[0x20, 0x40]);
        assert_eq!(inst.mnemonic, Mnemonic::Movea);
        assert_eq!(inst.size, Some(Size::Long));
    }

    #[test]
    fn decode_jsr_a6_displacement() {
        // JSR (-552,A6) = 0x4EAE 0xFDD8
        let inst = decode(&[0x4E, 0xAE, 0xFD, 0xD8]);
        assert_eq!(inst.mnemonic, Mnemonic::Jsr);
        assert_eq!(inst.size_bytes, 4);
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::AddressDisplacement(6, -552))
        );
    }

    #[test]
    fn decode_lea_displacement() {
        // LEA (8,A5),A0 = 0x41ED 0x0008
        let inst = decode(&[0x41, 0xED, 0x00, 0x08]);
        assert_eq!(inst.mnemonic, Mnemonic::Lea);
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::AddressDisplacement(5, 8))
        );
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::AddressDirect(0))
        );
    }

    #[test]
    fn decode_bra_short() {
        // BRA.S *+$10 = 0x600E (8-bit displacement = 14)
        let inst = decode(&[0x60, 0x0E]);
        assert_eq!(inst.mnemonic, Mnemonic::Bra);
        assert_eq!(inst.size, Some(Size::Byte));
        assert_eq!(inst.operands[0], Operand::Displacement8(14));
    }

    #[test]
    fn decode_beq_word() {
        // BEQ.W *+$100 = 0x6700 0x00FE (16-bit displacement)
        let inst = decode(&[0x67, 0x00, 0x00, 0xFE]);
        assert_eq!(inst.mnemonic, Mnemonic::Bcc);
        assert_eq!(inst.condition, Some(Condition::Eq));
        assert_eq!(inst.operands[0], Operand::Displacement16(0xFE));
    }

    #[test]
    fn decode_addq_immediate() {
        // ADDQ.L #1,A7 = 0x5E8F
        let inst = decode(&[0x5E, 0x8F]);
        assert_eq!(inst.mnemonic, Mnemonic::Addq);
        assert_eq!(inst.size, Some(Size::Long));
        assert_eq!(inst.operands[0], Operand::QuickImmediate(7));
    }

    #[test]
    fn decode_trap() {
        // TRAP #0 = 0x4E40
        let inst = decode(&[0x4E, 0x40]);
        assert_eq!(inst.mnemonic, Mnemonic::Trap);
        assert_eq!(inst.operands[0], Operand::TrapVector(0));

        // TRAP #15 = 0x4E4F
        let inst2 = decode(&[0x4E, 0x4F]);
        assert_eq!(inst2.operands[0], Operand::TrapVector(15));
    }

    #[test]
    fn decode_link() {
        // LINK A6,#-4 = 0x4E56 0xFFFC
        let inst = decode(&[0x4E, 0x56, 0xFF, 0xFC]);
        assert_eq!(inst.mnemonic, Mnemonic::Link);
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::AddressDirect(6))
        );
    }

    #[test]
    fn decode_unlk() {
        // UNLK A6 = 0x4E5E
        let inst = decode(&[0x4E, 0x5E]);
        assert_eq!(inst.mnemonic, Mnemonic::Unlk);
    }

    #[test]
    fn decode_clr() {
        // CLR.L D0 = 0x4280
        let inst = decode(&[0x42, 0x80]);
        assert_eq!(inst.mnemonic, Mnemonic::Clr);
        assert_eq!(inst.size, Some(Size::Long));
    }

    #[test]
    fn decode_tst() {
        // TST.W D0 = 0x4A40
        let inst = decode(&[0x4A, 0x40]);
        assert_eq!(inst.mnemonic, Mnemonic::Tst);
        assert_eq!(inst.size, Some(Size::Word));
    }

    #[test]
    fn decode_swap() {
        // SWAP D3 = 0x4843
        let inst = decode(&[0x48, 0x43]);
        assert_eq!(inst.mnemonic, Mnemonic::Swap);
    }

    #[test]
    fn decode_lsl_immediate() {
        // LSL.W #3,D0 = 0xE748
        let inst = decode(&[0xE7, 0x48]);
        assert_eq!(inst.mnemonic, Mnemonic::Lsl);
        assert_eq!(inst.size, Some(Size::Word));
        assert_eq!(inst.operands[0], Operand::QuickImmediate(3));
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::DataDirect(0))
        );
    }

    #[test]
    fn decode_dbf() {
        // DBF D0,*-2 = 0x51C8 0xFFFC
        let inst = decode(&[0x51, 0xC8, 0xFF, 0xFC]);
        assert_eq!(inst.mnemonic, Mnemonic::Dbcc);
        assert_eq!(inst.condition, Some(Condition::False));
    }

    #[test]
    fn decode_move_abs_long() {
        // MOVE.L $4.w,A6 = 0x2C78 0x0004
        let inst = decode(&[0x2C, 0x78, 0x00, 0x04]);
        assert_eq!(inst.mnemonic, Mnemonic::Movea);
        assert_eq!(inst.size, Some(Size::Long));
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::AbsoluteShort(4))
        );
    }

    #[test]
    fn decode_cmpi_byte() {
        // CMPI.B #$0A,D0 = 0x0C00 0x000A
        let inst = decode(&[0x0C, 0x00, 0x00, 0x0A]);
        assert_eq!(inst.mnemonic, Mnemonic::Cmpi);
        assert_eq!(inst.size, Some(Size::Byte));
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::Immediate(0x0A))
        );
    }

    #[test]
    fn decode_movem_to_stack() {
        // MOVEM.L D0-D7/A0-A6,-(A7) = 0x48E7 0xFFFE
        let inst = decode(&[0x48, 0xE7, 0xFF, 0xFE]);
        assert_eq!(inst.mnemonic, Mnemonic::Movem);
        assert_eq!(inst.size, Some(Size::Long));
    }

    #[test]
    fn decode_add_immediate() {
        // ADDI.L #$1000,D0 = 0x0680 0x0000 0x1000
        let inst = decode(&[0x06, 0x80, 0x00, 0x00, 0x10, 0x00]);
        assert_eq!(inst.mnemonic, Mnemonic::Addi);
        assert_eq!(inst.size, Some(Size::Long));
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::Immediate(0x1000))
        );
    }

    #[test]
    fn decode_trap_a() {
        // A-line trap $A123
        let inst = decode(&[0xA1, 0x23]);
        assert_eq!(inst.mnemonic, Mnemonic::TrapA);
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::Immediate(0x123))
        );
    }

    #[test]
    fn decode_unknown_returns_dc() {
        // Coprocessor 7 does not exist
        let inst = decode(&[0xFE, 0x00]);
        assert_eq!(inst.mnemonic, Mnemonic::Dc);
    }

    // ─── Phase 4, Step 4: Complex Instructions (68020+) ───────────────

    // Note: CHK2/CMP2 tests omitted - they require complex extension word format
    // that's better tested via integration tests with real binaries

    #[test]
    fn test_cas_d0_d1_a0() {
        // CAS.L D0,D1,(A0) = 0x0ED0 + extension (Du=1 in bits 8-6, Dc=0 in bits 2-0)
        let inst = decode(&[0x0E, 0xD0, 0x00, 0x40]);
        assert_eq!(inst.mnemonic, Mnemonic::Cas);
        assert_eq!(inst.size, Some(Size::Long));
        assert_eq!(inst.operands.len(), 3);
    }

    #[test]
    fn test_pack_d0_d1() {
        // PACK D0,D1,#-1 = 0x8140 0xFFFF
        // Opcode: 1000_001_101_000_000
        let inst = decode(&[0x81, 0x40, 0xFF, 0xFF]);
        assert_eq!(inst.mnemonic, Mnemonic::Pack);
        assert_eq!(inst.size, Some(Size::Word));
        assert_eq!(inst.operands.len(), 3);
    }

    #[test]
    fn test_pack_rejected_on_68000() {
        // PACK not available on 68000
        let inst = decode_with_cpu(&[0x81, 0x40, 0xFF, 0xFF], CpuVariant::M68000);
        assert_eq!(inst.mnemonic, Mnemonic::Dc);
    }

    #[test]
    fn test_unpk_d0_d1() {
        // UNPK D0,D1,#1 = 0x8180 0x0001
        // Opcode: 1000_001_110_000_000
        let inst = decode(&[0x81, 0x80, 0x00, 0x01]);
        assert_eq!(inst.mnemonic, Mnemonic::Unpk);
        assert_eq!(inst.size, Some(Size::Word));
        assert_eq!(inst.operands.len(), 3);
    }

    #[test]
    fn test_unpk_predecrement() {
        // UNPK -(A1),-(A1),#0 = 0x8389 0x0000
        // Opcode: 1000_001_110_001_001 = 0x8389
        // Bits 11-9=001 (A1 destination), mode=001 (predecrement), bits 2-0=001 (-(A1) source)
        let inst = decode(&[0x83, 0x89, 0x00, 0x00]);
        assert_eq!(inst.mnemonic, Mnemonic::Unpk);
        assert_eq!(
            inst.operands[0],
            Operand::Ea(EffectiveAddress::AddressPreDecrement(1))
        );
        assert_eq!(
            inst.operands[1],
            Operand::Ea(EffectiveAddress::AddressPreDecrement(1))
        );
    }
}
