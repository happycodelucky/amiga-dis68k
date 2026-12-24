//! Symbol resolution for Amiga 68k disassembly.
//!
//! Provides LVO (Library Vector Offset) tables for Amiga OS libraries,
//! labels for every location a program refers to, and a composable resolver
//! system for names supplied by the caller.

pub mod amiga;
pub(crate) mod hardware;
pub(crate) mod labels;
pub(crate) mod references;
pub mod resolver;
pub mod user;

pub use references::HunkAddress;
pub use resolver::{CompositeResolver, LvoResolver, SymbolResolver};
pub use user::{parse_symbols, HunkRange, UserInputError, UserSymbol};
