//! Reads disk images.
//!
//! An IPF or extended ADF file describes the magnetic pattern of each track.
//! Both become a [`BitTrack`](bits::BitTrack) first, from which the track
//! formats are decoded. A plain ADF has only the decoded sectors.

mod amigados;
mod bits;
mod extended_adf;
mod ipf;
mod sectors;
mod sensible;

use std::fmt;

use crate::error::DiskError;

/// The files on a disk.
#[derive(Debug, Clone)]
pub struct Disk {
    pub format: DiskFormat,
    /// The name of the volume.
    pub label: String,
    pub entries: Vec<Entry>,
    /// Damage that did not stop the disk from being read.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskFormat {
    /// The original AmigaDOS filesystem.
    OldFileSystem,
    /// The AmigaDOS fast filesystem.
    FastFileSystem,
    /// The disk system of Sensible Software's games.
    SensibleSoftware,
}

impl fmt::Display for DiskFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DiskFormat::OldFileSystem => "AmigaDOS (OFS)",
            DiskFormat::FastFileSystem => "AmigaDOS (FFS)",
            DiskFormat::SensibleSoftware => "Sensible Software",
        })
    }
}

/// A file or directory.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Names separated by `/`, from the root of the disk. The names are as the
    /// disk has them, so check them before using them as a path.
    pub path: String,
    pub kind: EntryKind,
}

#[derive(Debug, Clone)]
pub enum EntryKind {
    File(Vec<u8>),
    Directory,
}

/// Read the files from the contents of an ADF or IPF image.
pub fn read_disk(image: &[u8]) -> Result<Disk, DiskError> {
    let tracks = if image.starts_with(b"CAPS") {
        ipf::read_tracks(image)?
    } else if image.starts_with(extended_adf::MAGIC) {
        extended_adf::read_tracks(image)?
    } else if sectors::is_adf_size(image.len()) {
        let sectors = sectors::SectorImage::from_adf(image);
        return amigados::read(&sectors)?.ok_or(DiskError::UnknownFilesystem {
            standard_tracks: image.len() / sectors.track_size(),
            other_tracks: 0,
        });
    } else {
        return Err(DiskError::UnknownImage);
    };

    // A game can have an AmigaDOS boot track on a disk that is otherwise in
    // its own format, so look for those formats first.
    if let Some(disk) = sensible::read(&tracks) {
        return Ok(disk);
    }
    let (sectors, standard_tracks) = sectors::SectorImage::from_tracks(&tracks);
    if let Some(disk) = amigados::read(&sectors)? {
        return Ok(disk);
    }
    let used = tracks.iter().filter(|track| !track.is_empty()).count();
    Err(DiskError::UnknownFilesystem {
        standard_tracks,
        other_tracks: used.saturating_sub(standard_tracks),
    })
}
