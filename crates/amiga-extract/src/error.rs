use std::fmt;

/// Why a disk image could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskError {
    /// The file is not an ADF, extended ADF or IPF image.
    UnknownImage,
    /// The image ends before a structure does.
    Truncated { context: &'static str },
    /// A checksum inside an IPF file does not match.
    BadCrc { offset: usize },
    /// Something in the image has a value that makes no sense.
    Invalid { context: &'static str },
    /// The tracks were read, but hold no filesystem that is known here.
    UnknownFilesystem {
        /// Tracks in the standard AmigaDOS format.
        standard_tracks: usize,
        /// Tracks that hold data in some other format.
        other_tracks: usize,
    },
    /// An AmigaDOS disk of a kind that is not supported.
    UnsupportedFilesystem { dos_type: u8 },
}

impl fmt::Display for DiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiskError::UnknownImage => write!(f, "not an ADF or IPF disk image"),
            DiskError::Truncated { context } => write!(f, "the image ends inside {context}"),
            DiskError::BadCrc { offset } => {
                write!(f, "the IPF record at 0x{offset:X} has a bad checksum")
            }
            DiskError::Invalid { context } => write!(f, "invalid {context}"),
            DiskError::UnknownFilesystem {
                standard_tracks,
                other_tracks,
            } => write!(
                f,
                "no known filesystem: the disk uses its own format \
                 ({standard_tracks} AmigaDOS tracks, {other_tracks} others)"
            ),
            DiskError::UnsupportedFilesystem { dos_type } => {
                write!(f, "AmigaDOS filesystem DOS\\{dos_type} is not supported")
            }
        }
    }
}

impl std::error::Error for DiskError {}

/// Why a file could not be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// The file ends before a structure does.
    Truncated { context: &'static str },
    /// A part that the format requires is not there.
    Missing { context: &'static str },
    /// A checksum does not match.
    BadChecksum { context: &'static str },
    /// Something in the file has a value that makes no sense.
    Invalid { context: &'static str },
    /// The file uses a feature that is not supported.
    Unsupported { feature: String },
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaError::Truncated { context } => write!(f, "the file ends inside {context}"),
            MediaError::Missing { context } => write!(f, "no {context}"),
            MediaError::BadChecksum { context } => write!(f, "bad checksum of {context}"),
            MediaError::Invalid { context } => write!(f, "invalid {context}"),
            MediaError::Unsupported { feature } => write!(f, "{feature} is not supported"),
        }
    }
}

impl std::error::Error for MediaError {}
