//! The AmigaDOS filesystems, OFS and FFS.

use std::collections::HashSet;

use super::sectors::{SectorImage, SECTOR_SIZE};
use super::{Disk, DiskFormat, Entry, EntryKind};
use crate::bytes::{latin1, u32_at};
use crate::error::DiskError;

const TYPE_HEADER: u32 = 2;
const TYPE_DATA: u32 = 8;
const TYPE_LIST: u32 = 16;

const SECONDARY_ROOT: i32 = 1;
const SECONDARY_DIRECTORY: i32 = 2;
const SECONDARY_FILE: i32 = -3;
const SECONDARY_FILE_LINK: i32 = -4;

/// Offsets into a header block.
const HIGH_SEQUENCE: usize = 8;
const TABLE: usize = 24;
const TABLE_ENTRIES: usize = 72;
const FILE_SIZE: usize = 324;
const NAME: usize = 432;
const MAX_NAME: usize = 30;
const LINK_TARGET: usize = 468;
const HASH_CHAIN: usize = 496;
const EXTENSION: usize = 504;
const SECONDARY_TYPE: usize = 508;

/// The header of an OFS data block.
const OFS_DATA_SIZE: usize = 12;
const OFS_DATA: usize = 24;

/// Read a disk, or return `None` if it does not have this filesystem.
pub fn read(image: &SectorImage) -> Result<Option<Disk>, DiskError> {
    let Some(boot) = image.block(0) else {
        return Ok(None);
    };
    let root_index = image.volume_blocks() / 2;
    let root = image.block(root_index).filter(|root| {
        long(root, 0) == TYPE_HEADER
            && secondary_type(root) == SECONDARY_ROOT
            && checksum_is_right(root)
    });
    let (b"DOS", Some(root)) = (&boot[..3], root) else {
        return Ok(None);
    };
    let dos_type = boot[3];
    // The lowest bit is for FFS. The others change how names are looked up.
    // From 6 up, names are longer and stored elsewhere.
    if dos_type > 5 {
        return Err(DiskError::UnsupportedFilesystem { dos_type });
    }

    let fast = dos_type & 1 != 0;
    let mut reader = Reader {
        image,
        fast,
        visited: HashSet::from([root_index]),
        entries: Vec::new(),
        warnings: Vec::new(),
    };
    reader.read_directory(root, "");
    Ok(Some(Disk {
        format: if fast {
            DiskFormat::FastFileSystem
        } else {
            DiskFormat::OldFileSystem
        },
        label: name(root),
        entries: reader.entries,
        warnings: reader.warnings,
    }))
}

struct Reader<'a> {
    image: &'a SectorImage,
    fast: bool,
    /// Headers seen so far, so that a damaged disk cannot cause a loop.
    visited: HashSet<usize>,
    entries: Vec<Entry>,
    warnings: Vec<String>,
}

impl Reader<'_> {
    fn read_directory(&mut self, directory: &[u8], path: &str) {
        for slot in 0..TABLE_ENTRIES {
            let mut next = long(directory, TABLE + slot * 4) as usize;
            while next != 0 {
                if !self.visited.insert(next) {
                    self.warn(path, format!("block {next} is linked to twice"));
                    break;
                }
                let image = self.image;
                let Some(header) = image.block(next) else {
                    self.warn(path, format!("block {next} cannot be read"));
                    break;
                };
                if long(header, 0) != TYPE_HEADER || !checksum_is_right(header) {
                    self.warn(path, format!("block {next} is not a valid header"));
                    break;
                }
                self.read_entry(header, path);
                next = long(header, HASH_CHAIN) as usize;
            }
        }
    }

    fn read_entry(&mut self, header: &[u8], parent: &str) {
        let name = name(header).replace('/', "_");
        let path = match parent {
            "" => name,
            _ => format!("{parent}/{name}"),
        };
        match secondary_type(header) {
            SECONDARY_DIRECTORY => {
                self.add(path.clone(), EntryKind::Directory);
                self.read_directory(header, &path);
            }
            SECONDARY_FILE => {
                let data = self.read_file(header, &path);
                self.add(path, EntryKind::File(data));
            }
            SECONDARY_FILE_LINK => {
                let image = self.image;
                let target = image
                    .block(long(header, LINK_TARGET) as usize)
                    .filter(|target| secondary_type(target) == SECONDARY_FILE);
                match target {
                    Some(target) => {
                        let data = self.read_file(target, &path);
                        self.add(path, EntryKind::File(data));
                    }
                    None => self.warn(&path, "the link leads nowhere".into()),
                }
            }
            _ => self.warn(&path, "skipped, not a file or directory".into()),
        }
    }

    /// Read the contents of a file. Blocks that cannot be read become zeros.
    fn read_file(&mut self, header: &[u8], path: &str) -> Vec<u8> {
        let image = self.image;
        let declared = long(header, FILE_SIZE) as usize;
        let size = declared.min(image.volume_blocks() * SECTOR_SIZE);
        if size < declared {
            self.warn(path, "the size is larger than the disk".into());
        }

        let mut data = Vec::with_capacity(size);
        let mut damaged = 0;
        let mut seen = HashSet::new();
        let mut list = header;
        while data.len() < size {
            // The table is filled from its end.
            let used = (long(list, HIGH_SEQUENCE) as usize).min(TABLE_ENTRIES);
            for slot in (TABLE_ENTRIES - used..TABLE_ENTRIES).rev() {
                let left = size - data.len();
                let block = image.block(long(list, TABLE + slot * 4) as usize);
                let contents = block.and_then(|block| self.contents(block));
                match contents {
                    Some(contents) => data.extend(&contents[..contents.len().min(left)]),
                    None => {
                        damaged += 1;
                        let full = if self.fast {
                            SECTOR_SIZE
                        } else {
                            SECTOR_SIZE - OFS_DATA
                        };
                        data.resize(data.len() + full.min(left), 0);
                    }
                }
            }
            if data.len() == size {
                break;
            }
            let next = long(list, EXTENSION) as usize;
            let block = image
                .block(next)
                .filter(|block| long(block, 0) == TYPE_LIST && checksum_is_right(block));
            match block {
                Some(block) if seen.insert(next) => list = block,
                _ => {
                    self.warn(path, format!("only {} of {size} bytes found", data.len()));
                    return data;
                }
            }
        }
        if damaged > 0 {
            self.warn(path, format!("{damaged} blocks could not be read"));
        }
        data
    }

    /// The part of a data block that belongs to the file.
    fn contents<'b>(&self, block: &'b [u8]) -> Option<&'b [u8]> {
        if self.fast {
            return Some(block);
        }
        if long(block, 0) != TYPE_DATA || !checksum_is_right(block) {
            return None;
        }
        block[OFS_DATA..].get(..long(block, OFS_DATA_SIZE) as usize)
    }

    fn add(&mut self, path: String, kind: EntryKind) {
        self.entries.push(Entry { path, kind });
    }

    fn warn(&mut self, path: &str, message: String) {
        let path = if path.is_empty() { "/" } else { path };
        self.warnings.push(format!("{path}: {message}"));
    }
}

fn long(block: &[u8], offset: usize) -> u32 {
    u32_at(block, offset).unwrap_or(0)
}

fn secondary_type(block: &[u8]) -> i32 {
    long(block, SECONDARY_TYPE) as i32
}

fn name(header: &[u8]) -> String {
    let length = usize::from(header[NAME]).min(MAX_NAME);
    latin1(&header[NAME + 1..][..length])
}

/// The longwords of a block add up to zero.
fn checksum_is_right(block: &[u8]) -> bool {
    (0..SECTOR_SIZE / 4).fold(0u32, |sum, i| sum.wrapping_add(long(block, i * 4))) == 0
}
