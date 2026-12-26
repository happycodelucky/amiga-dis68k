//! The standard track format, and disks made up of 512-byte sectors.

use super::bits::{join, xor_checksum, BitTrack};

pub const SECTOR_SIZE: usize = 512;
const HEADS: usize = 2;
const CYLINDERS: usize = 80;
/// Drives can reach a few cylinders more than AmigaDOS uses.
const MAX_CYLINDERS: usize = 84;
const SECTORS_DOUBLE_DENSITY: usize = 11;
const SECTORS_HIGH_DENSITY: usize = 22;

/// The longwords of a sector after its sync: the header, a label, the two
/// checksums and the data, all stored as odd bits and then even bits.
const ENCODED_LONGWORDS: usize = 2 + 8 + 2 + 2 + 256;

/// Every sector of a disk, in order.
pub struct SectorImage {
    data: Vec<u8>,
    present: Vec<bool>,
    sectors_per_track: usize,
}

/// Is this the size of a plain ADF file?
pub fn is_adf_size(len: usize) -> bool {
    [SECTORS_DOUBLE_DENSITY, SECTORS_HIGH_DENSITY]
        .iter()
        .any(|sectors| {
            let cylinder = sectors * HEADS * SECTOR_SIZE;
            len.is_multiple_of(cylinder) && (CYLINDERS..=MAX_CYLINDERS).contains(&(len / cylinder))
        })
}

impl SectorImage {
    /// `data` must have a size that [`is_adf_size`] accepts.
    pub fn from_adf(data: &[u8]) -> Self {
        let double_density_limit = SECTORS_DOUBLE_DENSITY * HEADS * MAX_CYLINDERS * SECTOR_SIZE;
        SectorImage {
            data: data.to_vec(),
            present: vec![true; data.len() / SECTOR_SIZE],
            sectors_per_track: if data.len() > double_density_limit {
                SECTORS_HIGH_DENSITY
            } else {
                SECTORS_DOUBLE_DENSITY
            },
        }
    }

    /// Decode the tracks that are in the standard format. Also returns how
    /// many there were.
    pub fn from_tracks(tracks: &[BitTrack]) -> (Self, usize) {
        let mut found = Vec::new();
        let mut standard_tracks = 0;
        for (index, track) in tracks.iter().enumerate().take(CYLINDERS * HEADS) {
            let before = found.len();
            found.extend(
                decode_track(track)
                    .into_iter()
                    .filter(|sector| sector.track == index),
            );
            standard_tracks += usize::from(found.len() > before);
        }
        let high_density = found
            .iter()
            .any(|sector| sector.number >= SECTORS_DOUBLE_DENSITY);
        let sectors_per_track = if high_density {
            SECTORS_HIGH_DENSITY
        } else {
            SECTORS_DOUBLE_DENSITY
        };
        let count = CYLINDERS * HEADS * sectors_per_track;
        let mut image = SectorImage {
            data: vec![0; count * SECTOR_SIZE],
            present: vec![false; count],
            sectors_per_track,
        };
        for sector in found {
            let block = sector.track * sectors_per_track + sector.number;
            image.data[block * SECTOR_SIZE..][..SECTOR_SIZE].copy_from_slice(&sector.data);
            image.present[block] = true;
        }
        (image, standard_tracks)
    }

    pub fn track_size(&self) -> usize {
        self.sectors_per_track * SECTOR_SIZE
    }

    /// The number of blocks on the part of the disk that AmigaDOS uses.
    pub fn volume_blocks(&self) -> usize {
        CYLINDERS * HEADS * self.sectors_per_track
    }

    /// A block, or `None` if it is off the disk or could not be read.
    pub fn block(&self, index: usize) -> Option<&[u8]> {
        if !*self.present.get(index)? {
            return None;
        }
        self.data
            .get(index * SECTOR_SIZE..(index + 1) * SECTOR_SIZE)
    }
}

struct Sector {
    track: usize,
    number: usize,
    data: Vec<u8>,
}

/// Find the sectors on a track whose checksums are right.
fn decode_track(track: &BitTrack) -> Vec<Sector> {
    let mut sectors = Vec::new();
    for position in track.after_syncs() {
        let encoded = track.longwords(position, ENCODED_LONGWORDS);
        let (header, rest) = encoded.split_at(10);
        let (checksums, data) = rest.split_at(4);
        let [format, track_number, number, _] = join(header[0], header[1]).to_be_bytes();
        let valid = format == 0xFF
            && usize::from(number) < SECTORS_HIGH_DENSITY
            && xor_checksum(header) == join(checksums[0], checksums[1])
            && xor_checksum(data) == join(checksums[2], checksums[3]);
        if valid {
            let (odd, even) = data.split_at(data.len() / 2);
            sectors.push(Sector {
                track: track_number.into(),
                number: number.into(),
                data: odd
                    .iter()
                    .zip(even)
                    .flat_map(|(&odd, &even)| join(odd, even).to_be_bytes())
                    .collect(),
            });
        }
    }
    sectors
}

/// Write sectors as a track in the standard format.
pub fn encode_track(index: usize, data: &[u8]) -> BitTrack {
    /// Separate the odd and even bits, without clock bits.
    fn split(data: &[u8]) -> Vec<u8> {
        let half = |shift: u8| {
            data.as_chunks::<2>().0.iter().map(move |pair| {
                let mut packed = 0;
                for bit in (0..8).rev().step_by(2) {
                    packed = packed << 1 | (pair[0] >> (bit - 1 + shift)) & 1;
                }
                for bit in (0..8).rev().step_by(2) {
                    packed = packed << 1 | (pair[1] >> (bit - 1 + shift)) & 1;
                }
                packed
            })
        };
        half(1).chain(half(0)).collect()
    }

    /// The checksum of some data as it will be when encoded.
    fn checksum(packed: &[u8]) -> [u8; 4] {
        let mut track = BitTrack::default();
        track.push_encoded(packed, packed.len() * 8);
        xor_checksum(&track.longwords(0, packed.len() / 2)).to_be_bytes()
    }

    let count = data.len() / SECTOR_SIZE;
    let mut track = BitTrack::default();
    for (number, sector) in data.as_chunks::<SECTOR_SIZE>().0.iter().enumerate() {
        let info = [0xFF, index as u8, number as u8, (count - number) as u8];
        let mut header = split(&info);
        header.extend(split(&[0; 16]));
        let contents = split(sector);

        track.push_encoded(&[0, 0], 16);
        track.push_raw(&[0x44, 0x89, 0x44, 0x89], 32);
        for part in [
            &header,
            &split(&checksum(&header)),
            &split(&checksum(&contents)),
            &contents,
        ] {
            track.push_encoded(part, part.len() * 8);
        }
    }
    track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_survives_encoding() {
        let data: Vec<u8> = (0..11 * SECTOR_SIZE)
            .map(|i| (i * 7 + i / 256) as u8)
            .collect();
        let sectors = decode_track(&encode_track(5, &data));
        assert_eq!(sectors.len(), 11);
        for (number, sector) in sectors.iter().enumerate() {
            assert_eq!((sector.track, sector.number), (5, number));
            assert_eq!(sector.data, data[number * SECTOR_SIZE..][..SECTOR_SIZE]);
        }
    }

    #[test]
    fn adf_sizes() {
        assert!(is_adf_size(901_120));
        assert!(is_adf_size(1_802_240));
        assert!(is_adf_size(82 * 11_264));
        assert!(!is_adf_size(901_121));
        assert!(!is_adf_size(0));
    }
}
