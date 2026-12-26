mod analysis;
pub mod error;
pub mod hunk;
pub mod m68k;
pub mod output;
pub mod symbols;

pub use error::Error;
pub use hunk::object::parse_object_file;
pub use hunk::parser::parse_hunk_file;
pub use hunk::types::{
    AbsoluteSymbol, ExternalReference, FileKind, Hunk, HunkFile, HunkType, HunkWarning, MemoryType,
    Relocation, RelocationKind, Symbol,
};
pub use m68k::addressing::EffectiveAddress;
pub use m68k::decode::decode_instruction;
pub use m68k::instruction::{Condition, ControlRegister, Instruction, Mnemonic, Operand, Size};
pub use m68k::variants::{CpuSet, CpuVariant};
pub use output::disassembly::{disassemble, DisassembledHunk, Disassembly, Function, Row, RowKind};
pub use output::listing::{escape_controls, generate_listing, ListingLine, ListingOptions};
pub use symbols::{
    parse_symbols, CompositeResolver, HunkAddress, HunkRange, LvoResolver, SymbolResolver,
    UserInputError, UserSymbol,
};

/// Compiles the examples in the README so they cannot go stale.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct ReadmeDoctests;
