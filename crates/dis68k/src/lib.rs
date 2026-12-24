pub mod error;
pub mod hunk;
pub mod m68k;
pub mod output;
pub mod symbols;

pub use error::Error;
pub use hunk::parser::parse_hunk_file;
pub use hunk::types::{Hunk, HunkFile, HunkType, HunkWarning, MemoryType, Relocation, Symbol};
pub use m68k::addressing::EffectiveAddress;
pub use m68k::decode::decode_instruction;
pub use m68k::instruction::{Condition, Instruction, Mnemonic, Operand, Size};
pub use m68k::variants::CpuVariant;
pub use output::listing::{generate_listing, ListingLine, ListingOptions};
pub use symbols::{
    collect_branch_targets, AutoLabelResolver, CompositeResolver, HunkSymbolResolver, LvoResolver,
    SymbolResolver,
};

/// Compiles the examples in the README so they cannot go stale.
#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct ReadmeDoctests;
