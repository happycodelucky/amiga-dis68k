use super::addressing::{EffectiveAddress, IndexRegister};
use super::fpu::{FloatCondition, FloatControlRegisters, FloatOperation};
use super::mmu::{Caches, MmuCondition, MmuRegister};
use super::variants::{CpuSet, CpuVariant};

/// Operation size suffix (.b, .w, .l and the FPU's formats).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Byte,
    Word,
    Long,
    /// 32-bit floating point.
    Single,
    /// 64-bit floating point, or a 64-bit MMU register.
    Double,
    /// 80-bit floating point, stored in 96 bits.
    Extended,
    /// Packed decimal, 96 bits.
    Packed,
}

impl Size {
    /// Size suffix for Motorola syntax.
    pub fn suffix(&self) -> &'static str {
        match self {
            Size::Byte => ".b",
            Size::Word => ".w",
            Size::Long => ".l",
            Size::Single => ".s",
            Size::Double => ".d",
            Size::Extended => ".x",
            Size::Packed => ".p",
        }
    }

    /// Number of bytes this size occupies.
    pub fn bytes(&self) -> u8 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long | Size::Single => 4,
            Size::Double => 8,
            Size::Extended | Size::Packed => 12,
        }
    }
}

/// Condition codes for Bcc, DBcc, Scc, and TRAPcc instructions.
///
/// Apart from the last two, these correspond to the 4-bit condition field
/// (bits 11-8) in the opcode word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// 0000 — True (always)
    True,
    /// 0001 — False (never)
    False,
    /// 0010 — High (!C & !Z)
    Hi,
    /// 0011 — Low or Same (C | Z)
    Ls,
    /// 0100 — Carry Clear / High or Same (!C)
    Cc,
    /// 0101 — Carry Set / Low (C)
    Cs,
    /// 0110 — Not Equal (!Z)
    Ne,
    /// 0111 — Equal (Z)
    Eq,
    /// 1000 — Overflow Clear (!V)
    Vc,
    /// 1001 — Overflow Set (V)
    Vs,
    /// 1010 — Plus (!N)
    Pl,
    /// 1011 — Minus (N)
    Mi,
    /// 1100 — Greater or Equal
    Ge,
    /// 1101 — Less Than
    Lt,
    /// 1110 — Greater Than
    Gt,
    /// 1111 — Less or Equal
    Le,
    /// A condition of the FPU, for FBcc, FDBcc, FScc and FTRAPcc.
    Float(FloatCondition),
    /// A condition of the 68851, for PBcc, PDBcc, PScc and PTRAPcc.
    Mmu(MmuCondition),
}

impl Condition {
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0xF {
            0x0 => Condition::True,
            0x1 => Condition::False,
            0x2 => Condition::Hi,
            0x3 => Condition::Ls,
            0x4 => Condition::Cc,
            0x5 => Condition::Cs,
            0x6 => Condition::Ne,
            0x7 => Condition::Eq,
            0x8 => Condition::Vc,
            0x9 => Condition::Vs,
            0xA => Condition::Pl,
            0xB => Condition::Mi,
            0xC => Condition::Ge,
            0xD => Condition::Lt,
            0xE => Condition::Gt,
            0xF => Condition::Le,
            _ => unreachable!(),
        }
    }

    pub fn suffix(&self) -> &'static str {
        match self {
            Condition::True => "t",
            Condition::False => "f",
            Condition::Hi => "hi",
            Condition::Ls => "ls",
            Condition::Cc => "cc",
            Condition::Cs => "cs",
            Condition::Ne => "ne",
            Condition::Eq => "eq",
            Condition::Vc => "vc",
            Condition::Vs => "vs",
            Condition::Pl => "pl",
            Condition::Mi => "mi",
            Condition::Ge => "ge",
            Condition::Lt => "lt",
            Condition::Gt => "gt",
            Condition::Le => "le",
            Condition::Float(condition) => condition.suffix(),
            Condition::Mmu(condition) => condition.suffix(),
        }
    }
}

/// All 68k instruction mnemonics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mnemonic {
    // Data movement
    Move,
    Movea,
    Moveq,
    Movem,
    Movep,
    MoveFromSr,
    MoveFromCcr, // 68010+
    MoveToCcr,
    MoveToSr,
    MoveUsp,

    // Arithmetic
    Add,
    Adda,
    Addi,
    Addq,
    Addx,
    Sub,
    Suba,
    Subi,
    Subq,
    Subx,
    Muls,
    Mulu,
    Divs,
    Divu,
    Divsl, // 68020+ 32-bit dividend, separate remainder
    Divul, // 68020+ 32-bit dividend, separate remainder
    Neg,
    Negx,
    Ext,
    Extb, // 68020+ byte-to-long sign extend
    Clr,

    // Compare/test
    Cmp,
    Cmpa,
    Cmpi,
    Cmpm,
    Tst,

    // Logic
    And,
    Andi,
    Or,
    Ori,
    Eor,
    Eori,
    Not,

    // Shift/rotate
    Lsl,
    Lsr,
    Asl,
    Asr,
    Rol,
    Ror,
    Roxl,
    Roxr,

    // Bit manipulation
    Btst,
    Bset,
    Bclr,
    Bchg,

    // Bit field (68020+)
    Bftst,
    Bfextu,
    Bfchg,
    Bfexts,
    Bfclr,
    Bfffo,
    Bfset,
    Bfins,

    // BCD
    Abcd,
    Sbcd,
    Nbcd,

    // Program control
    Bra,
    Bsr,
    Bcc,
    Dbcc,
    Scc,
    Jmp,
    Jsr,
    Rts,
    Rte,
    Rtr,
    Nop,
    Illegal,
    Trap,
    Trapcc, // 68020+ conditional trap
    Trapv,
    Stop,

    // Stack/frame
    Link,
    Unlk,
    Pea,
    Lea,

    // Miscellaneous
    Exg,
    Swap,
    Tas,
    Chk,
    Chk2,  // 68020+ check against bounds pair
    Cmp2,  // 68020+ compare against bounds pair
    Cas,   // 68020+ compare and swap
    Cas2,  // 68020+ compare and swap dual
    Pack,  // 68020+ BCD pack
    Unpk,  // 68020+ BCD unpack
    Movec, // 68010+ move control register
    Moves, // 68010+ move address space
    Rtd,   // 68010+ return and deallocate
    Bkpt,  // 68010+ breakpoint
    Callm, // 68020 only: call module
    Rtm,   // 68020 only: return from module
    Reset,
    Move16, // 68040+ copy a cache line
    Lpstop, // 68060 low-power stop
    Halt,   // 68060
    Pulse,  // 68060

    // FPU (68881, 68882, 68040, 68060)
    /// FMOVE, FADD, FSIN and everything else that calculates.
    Float(FloatOperation),
    Fmovecr,
    Fmovem,
    /// FMOVE with FPCR, FPSR or FPIAR.
    FmoveControl,
    Fbcc,
    Fdbcc,
    Fscc,
    Ftrapcc,
    Fnop,
    Fsave,
    Frestore,

    // MMU (68851, 68030)
    Pmove,
    Pmovefd, // 68030: PMOVE that leaves the ATC alone
    Pflusha,
    Pflush,
    Pflushs, // 68851
    Pflushr, // 68851
    Ploadr,
    Ploadw,
    Ptestr,
    Ptestw,
    Pvalid,   // 68851
    Pbcc,     // 68851
    Pdbcc,    // 68851
    Pscc,     // 68851
    Ptrapcc,  // 68851
    Psave,    // 68851
    Prestore, // 68851

    // MMU and caches (68040, 68060)
    Pflushan,
    Pflushn,
    Plpar, // 68060
    Plpaw, // 68060
    Cinvl,
    Cinvp,
    Cinva,
    Cpushl,
    Cpushp,
    Cpusha,

    // Pseudo-instruction for unrecognized data
    Dc,
    TrapA, // A-line trap (Amiga system calls)
}

impl Mnemonic {
    pub fn name(&self) -> &'static str {
        match self {
            Mnemonic::Move => "move",
            Mnemonic::Movea => "movea",
            Mnemonic::Moveq => "moveq",
            Mnemonic::Movem => "movem",
            Mnemonic::Movep => "movep",
            Mnemonic::MoveFromSr => "move",
            Mnemonic::MoveFromCcr => "move",
            Mnemonic::MoveToCcr => "move",
            Mnemonic::MoveToSr => "move",
            Mnemonic::MoveUsp => "move",
            Mnemonic::Add => "add",
            Mnemonic::Adda => "adda",
            Mnemonic::Addi => "addi",
            Mnemonic::Addq => "addq",
            Mnemonic::Addx => "addx",
            Mnemonic::Sub => "sub",
            Mnemonic::Suba => "suba",
            Mnemonic::Subi => "subi",
            Mnemonic::Subq => "subq",
            Mnemonic::Subx => "subx",
            Mnemonic::Muls => "muls",
            Mnemonic::Mulu => "mulu",
            Mnemonic::Divs => "divs",
            Mnemonic::Divu => "divu",
            Mnemonic::Divsl => "divsl",
            Mnemonic::Divul => "divul",
            Mnemonic::Neg => "neg",
            Mnemonic::Negx => "negx",
            Mnemonic::Ext => "ext",
            Mnemonic::Extb => "extb",
            Mnemonic::Clr => "clr",
            Mnemonic::Cmp => "cmp",
            Mnemonic::Cmpa => "cmpa",
            Mnemonic::Cmpi => "cmpi",
            Mnemonic::Cmpm => "cmpm",
            Mnemonic::Tst => "tst",
            Mnemonic::And => "and",
            Mnemonic::Andi => "andi",
            Mnemonic::Or => "or",
            Mnemonic::Ori => "ori",
            Mnemonic::Eor => "eor",
            Mnemonic::Eori => "eori",
            Mnemonic::Not => "not",
            Mnemonic::Lsl => "lsl",
            Mnemonic::Lsr => "lsr",
            Mnemonic::Asl => "asl",
            Mnemonic::Asr => "asr",
            Mnemonic::Rol => "rol",
            Mnemonic::Ror => "ror",
            Mnemonic::Roxl => "roxl",
            Mnemonic::Roxr => "roxr",
            Mnemonic::Btst => "btst",
            Mnemonic::Bset => "bset",
            Mnemonic::Bclr => "bclr",
            Mnemonic::Bchg => "bchg",
            Mnemonic::Bftst => "bftst",
            Mnemonic::Bfextu => "bfextu",
            Mnemonic::Bfchg => "bfchg",
            Mnemonic::Bfexts => "bfexts",
            Mnemonic::Bfclr => "bfclr",
            Mnemonic::Bfffo => "bfffo",
            Mnemonic::Bfset => "bfset",
            Mnemonic::Bfins => "bfins",
            Mnemonic::Abcd => "abcd",
            Mnemonic::Sbcd => "sbcd",
            Mnemonic::Nbcd => "nbcd",
            Mnemonic::Bra => "bra",
            Mnemonic::Bsr => "bsr",
            Mnemonic::Bcc => "b",
            Mnemonic::Dbcc => "db",
            Mnemonic::Scc => "s",
            Mnemonic::Jmp => "jmp",
            Mnemonic::Jsr => "jsr",
            Mnemonic::Rts => "rts",
            Mnemonic::Rte => "rte",
            Mnemonic::Rtr => "rtr",
            Mnemonic::Nop => "nop",
            Mnemonic::Illegal => "illegal",
            Mnemonic::Trap => "trap",
            Mnemonic::Trapcc => "trap",
            Mnemonic::Trapv => "trapv",
            Mnemonic::Stop => "stop",
            Mnemonic::Link => "link",
            Mnemonic::Unlk => "unlk",
            Mnemonic::Pea => "pea",
            Mnemonic::Lea => "lea",
            Mnemonic::Exg => "exg",
            Mnemonic::Swap => "swap",
            Mnemonic::Tas => "tas",
            Mnemonic::Chk => "chk",
            Mnemonic::Chk2 => "chk2",
            Mnemonic::Cmp2 => "cmp2",
            Mnemonic::Cas => "cas",
            Mnemonic::Cas2 => "cas2",
            Mnemonic::Pack => "pack",
            Mnemonic::Unpk => "unpk",
            Mnemonic::Movec => "movec",
            Mnemonic::Moves => "moves",
            Mnemonic::Rtd => "rtd",
            Mnemonic::Bkpt => "bkpt",
            Mnemonic::Callm => "callm",
            Mnemonic::Rtm => "rtm",
            Mnemonic::Reset => "reset",
            Mnemonic::Move16 => "move16",
            Mnemonic::Lpstop => "lpstop",
            Mnemonic::Halt => "halt",
            Mnemonic::Pulse => "pulse",
            Mnemonic::Float(operation) => operation.name(),
            Mnemonic::Fmovecr => "fmovecr",
            Mnemonic::Fmovem => "fmovem",
            Mnemonic::FmoveControl => "fmove",
            Mnemonic::Fbcc => "fb",
            Mnemonic::Fdbcc => "fdb",
            Mnemonic::Fscc => "fs",
            Mnemonic::Ftrapcc => "ftrap",
            Mnemonic::Fnop => "fnop",
            Mnemonic::Fsave => "fsave",
            Mnemonic::Frestore => "frestore",
            Mnemonic::Pmove => "pmove",
            Mnemonic::Pmovefd => "pmovefd",
            Mnemonic::Pflusha => "pflusha",
            Mnemonic::Pflush => "pflush",
            Mnemonic::Pflushs => "pflushs",
            Mnemonic::Pflushr => "pflushr",
            Mnemonic::Ploadr => "ploadr",
            Mnemonic::Ploadw => "ploadw",
            Mnemonic::Ptestr => "ptestr",
            Mnemonic::Ptestw => "ptestw",
            Mnemonic::Pvalid => "pvalid",
            Mnemonic::Pbcc => "pb",
            Mnemonic::Pdbcc => "pdb",
            Mnemonic::Pscc => "ps",
            Mnemonic::Ptrapcc => "ptrap",
            Mnemonic::Psave => "psave",
            Mnemonic::Prestore => "prestore",
            Mnemonic::Pflushan => "pflushan",
            Mnemonic::Pflushn => "pflushn",
            Mnemonic::Plpar => "plpar",
            Mnemonic::Plpaw => "plpaw",
            Mnemonic::Cinvl => "cinvl",
            Mnemonic::Cinvp => "cinvp",
            Mnemonic::Cinva => "cinva",
            Mnemonic::Cpushl => "cpushl",
            Mnemonic::Cpushp => "cpushp",
            Mnemonic::Cpusha => "cpusha",
            Mnemonic::Dc => "dc",
            Mnemonic::TrapA => "trapa",
        }
    }

    /// Returns true if this mnemonic takes a condition code suffix.
    pub fn is_conditional(&self) -> bool {
        matches!(
            self,
            Mnemonic::Bcc
                | Mnemonic::Dbcc
                | Mnemonic::Scc
                | Mnemonic::Trapcc
                | Mnemonic::Fbcc
                | Mnemonic::Fdbcc
                | Mnemonic::Fscc
                | Mnemonic::Ftrapcc
                | Mnemonic::Pbcc
                | Mnemonic::Pdbcc
                | Mnemonic::Pscc
                | Mnemonic::Ptrapcc
        )
    }
}

/// An operand of a decoded instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// An effective address operand.
    Ea(EffectiveAddress),
    /// A register list for MOVEM (bitmask of d0-d7/a0-a7).
    RegisterList(u16),
    /// Quick immediate for ADDQ/SUBQ (1-8).
    QuickImmediate(u8),
    /// MOVEQ immediate (signed 8-bit, sign-extended to 32).
    MoveqImmediate(i8),
    /// 8-bit branch displacement (byte-size Bcc/BRA/BSR).
    Displacement8(i8),
    /// 16-bit branch displacement.
    Displacement16(i16),
    /// 32-bit branch displacement (68020+ long branch).
    Displacement32(i32),
    /// TRAP vector number (0-15).
    TrapVector(u8),
    /// Condition code register (CCR).
    Ccr,
    /// Status register (SR).
    Sr,
    /// User stack pointer (USP).
    Usp,
    /// Bit field specifier {offset:width} (68020+).
    BitField {
        offset: BitFieldParam,
        width: BitFieldParam,
    },
    /// Two data registers, such as the halves of a 64-bit product `d0:d1`
    /// (68020+).
    DataRegisterPair(u8, u8),
    /// The two memory operands of CAS2, such as `(a0):(d1)` (68020+).
    IndirectPair(IndexRegister, IndexRegister),
    /// A register that only MOVEC can reach (68010+).
    ControlRegister(ControlRegister),
    /// FP0-FP7.
    FloatRegister(u8),
    /// The two results of FSINCOS: cosine, then sine.
    FloatRegisterPair(u8, u8),
    /// A register list for FMOVEM. Bit 0 is FP0, whatever the encoding.
    FloatRegisterList(u8),
    /// The data register that holds FMOVEM's register list.
    FloatRegisterListIn(u8),
    /// FPCR, FPSR and FPIAR.
    FloatControl(FloatControlRegisters),
    /// An immediate in one of the FPU's formats, or a 64-bit MMU register. The
    /// instruction's size gives its length.
    WideImmediate(u128),
    /// How many digits FMOVE.P writes: a number, or a data register. It
    /// follows the operand before it, as in `(a0){#17}`.
    KFactor(KFactor),
    /// An on-chip MMU register, or one of the 68851's.
    MmuRegister(MmuRegister),
    /// Which caches to clear (68040+).
    Caches(Caches),
}

/// How many digits FMOVE.P writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KFactor {
    Immediate(i8),
    Register(u8),
}

/// Registers accessed with MOVEC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRegister {
    /// Source function code
    Sfc,
    /// Destination function code
    Dfc,
    /// User stack pointer
    Usp,
    /// Vector base register
    Vbr,
    /// Cache control register (68020+)
    Cacr,
    /// Cache address register (68020 and 68030)
    Caar,
    /// Master stack pointer (68020 to 68040)
    Msp,
    /// Interrupt stack pointer (68020 to 68040)
    Isp,
    /// Translation control register (68040+)
    Tc,
    /// Instruction transparent translation registers (68040+)
    Itt0,
    Itt1,
    /// Data transparent translation registers (68040+)
    Dtt0,
    Dtt1,
    /// MMU status register (68040)
    Mmusr,
    /// User root pointer (68040+)
    Urp,
    /// Supervisor root pointer (68040+)
    Srp,
    /// Bus control register (68060)
    Buscr,
    /// Processor configuration register (68060)
    Pcr,
}

impl ControlRegister {
    /// Look up the 12-bit number in MOVEC's extension word.
    pub fn from_bits(bits: u16) -> Option<Self> {
        Some(match bits {
            0x000 => ControlRegister::Sfc,
            0x001 => ControlRegister::Dfc,
            0x002 => ControlRegister::Cacr,
            0x003 => ControlRegister::Tc,
            0x004 => ControlRegister::Itt0,
            0x005 => ControlRegister::Itt1,
            0x006 => ControlRegister::Dtt0,
            0x007 => ControlRegister::Dtt1,
            0x008 => ControlRegister::Buscr,
            0x800 => ControlRegister::Usp,
            0x801 => ControlRegister::Vbr,
            0x802 => ControlRegister::Caar,
            0x803 => ControlRegister::Msp,
            0x804 => ControlRegister::Isp,
            0x805 => ControlRegister::Mmusr,
            0x806 => ControlRegister::Urp,
            0x807 => ControlRegister::Srp,
            0x808 => ControlRegister::Pcr,
            _ => return None,
        })
    }

    pub fn name(&self) -> &'static str {
        match self {
            ControlRegister::Sfc => "sfc",
            ControlRegister::Dfc => "dfc",
            ControlRegister::Usp => "usp",
            ControlRegister::Vbr => "vbr",
            ControlRegister::Cacr => "cacr",
            ControlRegister::Caar => "caar",
            ControlRegister::Msp => "msp",
            ControlRegister::Isp => "isp",
            ControlRegister::Tc => "tc",
            ControlRegister::Itt0 => "itt0",
            ControlRegister::Itt1 => "itt1",
            ControlRegister::Dtt0 => "dtt0",
            ControlRegister::Dtt1 => "dtt1",
            ControlRegister::Mmusr => "mmusr",
            ControlRegister::Urp => "urp",
            ControlRegister::Srp => "srp",
            ControlRegister::Buscr => "buscr",
            ControlRegister::Pcr => "pcr",
        }
    }

    /// The CPUs that have this register.
    pub fn cpus(&self) -> CpuSet {
        use CpuVariant::*;
        match self {
            ControlRegister::Sfc
            | ControlRegister::Dfc
            | ControlRegister::Usp
            | ControlRegister::Vbr => M68010.into(),
            ControlRegister::Cacr => M68020.into(),
            ControlRegister::Caar => CpuSet::range(M68020, M68030),
            ControlRegister::Msp | ControlRegister::Isp => CpuSet::range(M68020, M68040),
            ControlRegister::Mmusr => CpuSet::only(M68040),
            ControlRegister::Tc
            | ControlRegister::Itt0
            | ControlRegister::Itt1
            | ControlRegister::Dtt0
            | ControlRegister::Dtt1
            | ControlRegister::Urp
            | ControlRegister::Srp => M68040.into(),
            ControlRegister::Buscr | ControlRegister::Pcr => CpuSet::only(M68060),
        }
    }
}

/// A bit field parameter — either an immediate value or a data register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitFieldParam {
    /// Immediate value (0-31 for an offset, 1-32 for a width).
    Immediate(u8),
    /// Data register D0-D7.
    Register(u8),
}

/// A fully decoded 68k instruction.
#[derive(Debug, Clone)]
pub struct Instruction {
    /// Address of this instruction within the hunk.
    pub address: u32,
    /// Total instruction length in bytes.
    pub size_bytes: u8,
    /// The raw instruction bytes.
    pub raw_bytes: Vec<u8>,
    /// The operation mnemonic.
    pub mnemonic: Mnemonic,
    /// Operation size (.b/.w/.l), if applicable.
    pub size: Option<Size>,
    /// Condition code for Bcc/Scc/DBcc.
    pub condition: Option<Condition>,
    /// Operands (typically 0-2).
    pub operands: Vec<Operand>,
    /// For each operand, the byte offset within the instruction of its first
    /// extension word. `None` if it has none, or if it is a register list or a
    /// [`WideImmediate`](Operand::WideImmediate). Branch displacements have
    /// [`Instruction::branch_base`] instead.
    pub extension_offsets: Vec<Option<u8>>,
    /// The CPUs that have this instruction.
    pub cpus: CpuSet,
}

impl Instruction {
    /// The address that a branch adds its displacement to: that of the
    /// displacement itself, or for a short branch the next word.
    pub fn branch_base(&self) -> u32 {
        // The displacement is the last part of every branch
        let width = match self.operands.last() {
            Some(Operand::Displacement16(_)) => 2,
            Some(Operand::Displacement32(_)) => 4,
            _ => 0,
        };
        self.address + u32::from(self.size_bytes) - width
    }
}
