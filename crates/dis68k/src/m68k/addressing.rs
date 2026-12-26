use super::instruction::Size;

/// Effective address — represents one of the 68k's 14 addressing modes.
///
/// The 68k encodes effective addresses using a 3-bit mode field and a
/// 3-bit register field. Modes 0-6 use the register field directly;
/// mode 7 overloads the register field to select among absolute,
/// PC-relative, and immediate modes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectiveAddress {
    /// Dn — data register direct
    DataDirect(u8),
    /// An — address register direct
    AddressDirect(u8),
    /// (An) — address register indirect
    AddressIndirect(u8),
    /// (An)+ — address register indirect with postincrement
    AddressPostIncrement(u8),
    /// -(An) — address register indirect with predecrement
    AddressPreDecrement(u8),
    /// (d16,An) — address register indirect with 16-bit displacement
    AddressDisplacement(u8, i16),
    /// (d8,An,Xn.size*scale) — address register indirect with index
    AddressIndex {
        reg: u8,
        index_reg: IndexRegister,
        index_size: Size,
        scale: u8,
        displacement: i8,
    },
    /// (xxx).W — absolute short (16-bit, sign-extended to 32)
    AbsoluteShort(u16),
    /// (xxx).L — absolute long (32-bit)
    AbsoluteLong(u32),
    /// (d16,PC) — PC-relative with 16-bit displacement
    PcDisplacement(i16),
    /// (d8,PC,Xn.size*scale) — PC-relative with index
    PcIndex {
        index_reg: IndexRegister,
        index_size: Size,
        scale: u8,
        displacement: i8,
    },
    /// #imm — immediate value
    Immediate(u32),

    // ─── 68020+ Extended Addressing Modes ────────────────────────────────
    /// (bd,An,Xn.size*scale) — base displacement with scaled index (68020+)
    AddressBaseDisplacement {
        reg: u8,
        /// Base register suppressed (ZAn): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
    /// ([bd,An],Xn.size*scale,od) — memory indirect post-indexed (68020+)
    AddressMemoryIndirectPost {
        reg: u8,
        /// Base register suppressed (ZAn): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        outer_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
    /// ([bd,An,Xn.size*scale],od) — memory indirect pre-indexed (68020+)
    AddressMemoryIndirectPre {
        reg: u8,
        /// Base register suppressed (ZAn): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        outer_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
    /// (bd,PC,Xn.size*scale) — PC-relative base displacement with scaled index (68020+)
    PcBaseDisplacement {
        /// PC suppressed (ZPC): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
    /// ([bd,PC],Xn.size*scale,od) — PC-relative memory indirect post-indexed (68020+)
    PcMemoryIndirectPost {
        /// PC suppressed (ZPC): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        outer_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
    /// ([bd,PC,Xn.size*scale],od) — PC-relative memory indirect pre-indexed (68020+)
    PcMemoryIndirectPre {
        /// PC suppressed (ZPC): it contributes zero.
        base_suppressed: bool,
        base_disp: i32,
        outer_disp: i32,
        index_reg: Option<IndexRegister>,
        index_size: Option<Size>,
        scale: u8,
    },
}

/// Identifies an index register used in indexed addressing modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexRegister {
    /// Data register D0-D7
    Data(u8),
    /// Address register A0-A7
    Address(u8),
}

impl std::fmt::Display for IndexRegister {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IndexRegister::Data(n) => write!(f, "d{n}"),
            IndexRegister::Address(n) => write!(f, "a{n}"),
        }
    }
}

impl EffectiveAddress {
    /// True for modes encoded with extension words after the opcode.
    pub(crate) fn has_extension(&self) -> bool {
        !matches!(
            self,
            EffectiveAddress::DataDirect(_)
                | EffectiveAddress::AddressDirect(_)
                | EffectiveAddress::AddressIndirect(_)
                | EffectiveAddress::AddressPostIncrement(_)
                | EffectiveAddress::AddressPreDecrement(_)
        )
    }

    /// The first CPU with this addressing mode. All later ones have it too.
    pub fn min_cpu(&self) -> super::variants::CpuVariant {
        use super::variants::CpuVariant;
        match self {
            // 68020+ extended addressing modes
            EffectiveAddress::AddressBaseDisplacement { .. }
            | EffectiveAddress::AddressMemoryIndirectPost { .. }
            | EffectiveAddress::AddressMemoryIndirectPre { .. }
            | EffectiveAddress::PcBaseDisplacement { .. }
            | EffectiveAddress::PcMemoryIndirectPost { .. }
            | EffectiveAddress::PcMemoryIndirectPre { .. } => CpuVariant::M68020,

            // Scaled indexing; earlier CPUs ignore the scale
            EffectiveAddress::AddressIndex { scale, .. }
            | EffectiveAddress::PcIndex { scale, .. }
                if *scale > 1 =>
            {
                CpuVariant::M68020
            }

            // All other modes are 68000
            _ => CpuVariant::M68000,
        }
    }
}

/// A set of addressing modes, used to say which operands an instruction accepts.
///
/// The names follow the categories in the M68000 Programmer's Reference Manual.
/// Bits 0-6 are modes 0-6; bits 7-11 are mode 7, registers 0-4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EaClass(u16);

impl EaClass {
    pub(crate) const DATA_REGISTER: Self = EaClass(1 << 0);
    pub(crate) const ADDRESS_REGISTER: Self = EaClass(1 << 1);
    pub(crate) const POSTINCREMENT: Self = EaClass(1 << 3);
    pub(crate) const PREDECREMENT: Self = EaClass(1 << 4);
    pub(crate) const PC_RELATIVE: Self = EaClass(0b11 << 9);
    /// Every mode.
    pub(crate) const ANY: Self = EaClass(0xFFF);
    /// Everything except An.
    pub(crate) const DATA: Self = EaClass(0xFFD);
    /// Writable operands: no PC-relative or immediate modes.
    pub(crate) const ALTERABLE: Self = EaClass(0x1FF);
    pub(crate) const DATA_ALTERABLE: Self = EaClass(0x1FD);
    pub(crate) const MEMORY_ALTERABLE: Self = EaClass(0x1FC);
    /// Memory operands with a fixed address: (An), (d,An), indexed, absolute.
    pub(crate) const CONTROL_ALTERABLE: Self = EaClass(0x1E4);
    /// `CONTROL_ALTERABLE` plus PC-relative.
    pub(crate) const CONTROL: Self = EaClass(0x7E4);

    /// Modes a plain source operand may use: An is not available as a byte.
    pub(crate) fn source(size: Size) -> Self {
        if size == Size::Byte {
            Self::DATA
        } else {
            Self::ANY
        }
    }

    pub(crate) const fn or(self, other: Self) -> Self {
        EaClass(self.0 | other.0)
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        EaClass(self.0 & !other.0)
    }

    pub(crate) fn contains(self, mode: u8, reg: u8) -> bool {
        let bit = match (mode, reg) {
            (0..=6, _) => mode,
            (7, 0..=4) => 7 + reg,
            _ => return false,
        };
        self.0 & (1 << bit) != 0
    }
}
