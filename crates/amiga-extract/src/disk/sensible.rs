//! The disk system of Sensible Software's games, such as Cannon Fodder.
//!
//! This was worked out from the loader in the boot block of that game. See
//! `docs/research/sensible-disk-format.md`.

use super::bits::{join, BitTrack};
use super::{Disk, DiskFormat, Entry, EntryKind};
use crate::bytes::{latin1, slice, u16_at, u32_at};

const MAGIC: u32 = u32::from_be_bytes(*b"SOS6");
const HEADER_LONGWORDS: usize = 3;
const TRACK_LONGWORDS: usize = HEADER_LONGWORDS + SECTORS * SECTOR_SIZE / 4;
const SECTORS: usize = 12;
const SECTOR_SIZE: usize = 512;
/// The rest of a sector is the track and number of the next one.
const SECTOR_DATA: usize = SECTOR_SIZE - 2;

const DIRECTORY_TRACK: usize = 2;
const DIRECTORY_ENTRY: usize = 32;
/// Offsets into a directory entry.
const NAME_LENGTH: usize = 22;
const FIRST_TRACK: usize = 26;
const FIRST_SECTOR: usize = 27;
const FILE_SIZE: usize = 28;
/// The first entry has the name of the disk, and here the number of files.
const FILE_COUNT: usize = 26;

/// Read a disk, or return `None` if it does not have this format.
pub fn read(tracks: &[BitTrack]) -> Option<Disk> {
    let mut decoded: Vec<Option<Vec<u8>>> = vec![None; tracks.len().next_multiple_of(2)];
    for (index, track) in tracks.iter().enumerate() {
        // The sides are the other way round from AmigaDOS.
        let number = index ^ 1;
        decoded[number] = decode_track(track, number);
    }
    let directory = decoded.get(DIRECTORY_TRACK)?.as_deref()?;

    let mut disk = Disk {
        format: DiskFormat::SensibleSoftware,
        label: name(directory),
        entries: Vec::new(),
        warnings: Vec::new(),
    };
    let count = usize::from(u16_at(directory, FILE_COUNT)?);
    let files = directory.as_chunks::<DIRECTORY_ENTRY>().0.iter().skip(1);
    if count > files.len() {
        disk.warnings.push(format!(
            "the directory should have {count} files but has room for {}",
            files.len()
        ));
    }
    // Entries after these are left over from deleted files.
    for entry in files.take(count) {
        let path = name(entry).replace('/', "_");
        let size = u32_at(entry, FILE_SIZE)? as usize;
        let start = (entry[FIRST_TRACK], entry[FIRST_SECTOR]);
        let data = read_file(&decoded, start, size);
        if data.len() < size {
            disk.warnings
                .push(format!("{path}: only {} of {size} bytes found", data.len()));
        }
        disk.entries.push(Entry {
            path,
            kind: EntryKind::File(data),
        });
    }
    Some(disk)
}

fn name(entry: &[u8]) -> String {
    let field = &entry[..NAME_LENGTH];
    latin1(field.split(|&byte| byte == 0).next().unwrap_or(field))
}

/// Follow a file from sector to sector, until its end or the first sector
/// that is missing.
fn read_file(tracks: &[Option<Vec<u8>>], start: (u8, u8), size: usize) -> Vec<u8> {
    let mut data = Vec::new();
    let (mut track, mut sector) = start;
    // A file cannot use more sectors than there are, even if its links loop.
    for _ in 0..tracks.len() * SECTORS {
        if data.len() >= size {
            break;
        }
        let Some(contents) = tracks
            .get(usize::from(track))
            .and_then(Option::as_ref)
            .and_then(|contents| slice(contents, usize::from(sector) * SECTOR_SIZE, SECTOR_SIZE))
        else {
            break;
        };
        let (part, link) = contents.split_at(SECTOR_DATA);
        data.extend(part);
        (track, sector) = (link[0], link[1]);
    }
    data.truncate(size);
    data
}

/// Decode a track if it has this format, the right number and no errors.
fn decode_track(track: &BitTrack, number: usize) -> Option<Vec<u8>> {
    track.after_syncs().into_iter().find_map(|position| {
        let encoded = track.longwords(position, TRACK_LONGWORDS * 2);
        // The even bits come first, unlike in AmigaDOS.
        let (even, odd) = encoded.split_at(TRACK_LONGWORDS);
        let longwords: Vec<u32> = odd.iter().zip(even).map(|(&o, &e)| join(o, e)).collect();
        let (header, data) = longwords.split_at(HEADER_LONGWORDS);
        let sum = data
            .iter()
            .fold(header[0].wrapping_add(header[2]), |sum, &value| {
                sum.wrapping_add(value)
            });
        // The upper half of the last header longword varies.
        let valid = header[0] == MAGIC
            && header[1] == sum
            && header[2] & 0xFFFF == u32::try_from(number).ok()?;
        valid.then(|| data.iter().flat_map(|value| value.to_be_bytes()).collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_track(number: usize, data: &[u8]) -> BitTrack {
        let mut longwords = vec![MAGIC, 0, 0x2AAA_0000 | number as u32];
        longwords.extend(data.as_chunks().0.iter().map(|&b| u32::from_be_bytes(b)));
        longwords[1] = longwords.iter().fold(0u32, |sum, &v| sum.wrapping_add(v));
        let mut track = BitTrack::default();
        track.push_raw(&0x4489_4489u32.to_be_bytes(), 32);
        for shift in [0, 1] {
            for value in &longwords {
                let mut half = 0u16;
                for bit in (0..16).rev() {
                    half = half << 1 | (value >> (bit * 2 + shift) & 1) as u16;
                }
                track.push_encoded(&half.to_be_bytes(), 16);
            }
        }
        track
    }

    fn entry(name: &str, start: (u8, u8), size: u32) -> Vec<u8> {
        let mut entry = name.as_bytes().to_vec();
        entry.resize(FIRST_TRACK, 0);
        entry.extend([start.0, start.1]);
        entry.extend(size.to_be_bytes());
        entry
    }

    /// Two files, the first of which is split over two tracks.
    fn disk() -> Vec<BitTrack> {
        let mut directory = entry("Test", (0, 2), 0);
        directory.extend(entry("big", (3, 11), 700));
        directory.extend(entry("a/b", (3, 0), 3));
        directory.extend(entry("deleted", (99, 99), 5));
        directory.resize(SECTORS * SECTOR_SIZE, 0);

        let mut third = vec![0; SECTORS * SECTOR_SIZE];
        third[..3].copy_from_slice(b"abc");
        third[11 * SECTOR_SIZE..].fill(1);
        third[11 * SECTOR_SIZE + SECTOR_DATA..].copy_from_slice(&[4, 5]);
        let mut fourth = vec![0; SECTORS * SECTOR_SIZE];
        fourth[5 * SECTOR_SIZE..][..SECTOR_DATA].fill(2);

        vec![
            BitTrack::default(),
            BitTrack::default(),
            encode_track(3, &third),
            encode_track(2, &directory),
            BitTrack::default(),
            encode_track(4, &fourth),
        ]
    }

    fn contents(disk: &Disk, index: usize) -> &[u8] {
        match &disk.entries[index].kind {
            EntryKind::File(data) => data,
            EntryKind::Directory => panic!("a directory"),
        }
    }

    #[test]
    fn follows_files_between_tracks() {
        let disk = read(&disk()).unwrap();
        assert_eq!(disk.label, "Test");
        assert_eq!(disk.warnings, [""; 0]);
        assert_eq!(disk.entries.len(), 2);
        assert_eq!(contents(&disk, 0), [vec![1; 510], vec![2; 190]].concat());
        assert_eq!(disk.entries[1].path, "a_b");
        assert_eq!(contents(&disk, 1), b"abc");
    }

    #[test]
    fn warns_about_a_missing_track() {
        let mut tracks = disk();
        tracks[5] = BitTrack::default();
        let disk = read(&tracks).unwrap();
        assert_eq!(contents(&disk, 0).len(), 510);
        assert_eq!(disk.warnings, ["big: only 510 of 700 bytes found"]);
    }

    #[test]
    fn other_tracks_are_not_mistaken_for_this_format() {
        assert!(read(&[]).is_none());
        let standard = super::super::sectors::encode_track(3, &[0; 11 * 512]);
        assert!(read(&vec![standard; 4]).is_none());
    }
}
