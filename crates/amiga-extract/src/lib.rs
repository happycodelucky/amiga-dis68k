//! Reads files from Amiga disk images and converts them to modern formats.
//!
//! [`read_disk`] takes the contents of an ADF or IPF file and returns the
//! files on the disk. [`convert_files`] turns the ones it knows into PNG and
//! WAV. Neither does any I/O.

mod bytes;
mod convert;
mod crc;
mod disk;
mod error;
mod guess;
mod media;

pub use convert::{convert_files, Conversion, ConversionKind, Output, Source};
pub use disk::{read_disk, Disk, DiskFormat, Entry, EntryKind};
pub use error::{DiskError, MediaError};
pub use guess::{guess_pictures, Guess};
pub use media::powerpacker::unpack as unpack_powerpacker;
pub use media::rnc::unpack as unpack_rnc;
