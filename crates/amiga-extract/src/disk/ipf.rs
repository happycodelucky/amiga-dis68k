//! IPF, the format of the Software Preservation Society.
//!
//! The file is a list of records. An `IMGE` record describes a track and a
//! `DATA` record with the same key holds its contents, as blocks of sync
//! marks, data and gaps. Data is stored without its clock bits.

use std::collections::HashMap;

use super::bits::BitTrack;
use crate::bytes::{slice, u32_at};
use crate::crc::Crc32;
use crate::error::DiskError;

const RECORD_HEADER: usize = 12;
const BLOCK_DESCRIPTOR: usize = 32;
/// More than any drive can reach.
const MAX_CYLINDERS: u32 = 100;
/// Longer than any track, even a high density one.
const MAX_TRACK_BITS: usize = 1 << 20;

const ENCODER_RAW: u32 = 2;
const FLAG_SIZES_IN_BITS: u32 = 4;

struct TrackInfo {
    index: usize,
    blocks: usize,
    key: u32,
}

/// Read every track. Track 0 is cylinder 0 head 0, and 1 is the other side.
pub fn read_tracks(image: &[u8]) -> Result<Vec<BitTrack>, DiskError> {
    let mut infos = Vec::new();
    let mut contents: HashMap<u32, &[u8]> = HashMap::new();

    let mut offset = 0;
    while offset < image.len() {
        let truncated = DiskError::Truncated {
            context: "an IPF record",
        };
        let length = u32_at(image, offset + 4).ok_or(truncated.clone())? as usize;
        let record = slice(image, offset, length).ok_or(truncated.clone())?;
        if length < RECORD_HEADER {
            return Err(DiskError::Invalid {
                context: "IPF record length",
            });
        }
        let crc = Crc32::new().add(&record[..8]).add(&[0; 4]);
        if u32_at(record, 8) != Some(crc.add(&record[RECORD_HEADER..]).finish()) {
            return Err(DiskError::BadCrc { offset });
        }
        let field = |index: usize| u32_at(record, RECORD_HEADER + index * 4);
        let required = |index| field(index).ok_or(truncated.clone());
        let mut next = offset + length;

        match &record[..4] {
            b"IMGE" => {
                let (cylinder, head) = (required(0)?, required(1)?);
                if cylinder >= MAX_CYLINDERS || head > 1 {
                    return Err(DiskError::Invalid {
                        context: "IPF track number",
                    });
                }
                infos.push(TrackInfo {
                    index: (cylinder * 2 + head) as usize,
                    blocks: required(10)? as usize,
                    key: required(13)?,
                });
            }
            b"DATA" => {
                let size = required(0)? as usize;
                let data = slice(image, next, size).ok_or(truncated.clone())?;
                if size > 0 && required(2)? != Crc32::new().add(data).finish() {
                    return Err(DiskError::BadCrc { offset });
                }
                contents.insert(required(3)?, data);
                next += size;
            }
            _ => {}
        }
        offset = next;
    }

    let count = infos.iter().map(|info| info.index + 1).max().unwrap_or(0);
    let mut tracks = vec![BitTrack::default(); count];
    for info in infos {
        if let Some(data) = contents.get(&info.key) {
            tracks[info.index] = read_blocks(data, info.blocks).ok_or(DiskError::Invalid {
                context: "IPF track data",
            })?;
        }
    }
    Ok(tracks)
}

fn read_blocks(data: &[u8], count: usize) -> Option<BitTrack> {
    let mut track = BitTrack::default();
    for index in 0..count {
        let descriptor = slice(data, index.checked_mul(BLOCK_DESCRIPTOR)?, BLOCK_DESCRIPTOR)?;
        let field = |index: usize| u32_at(descriptor, index * 4);
        let (data_bits, gap_bits) = (field(0)? as usize, field(1)? as usize);
        let (encoder, flags) = (field(4)?, field(5)?);
        let gap_value = field(6)? as u8;
        if data_bits > 0 {
            read_stream(
                data,
                field(7)? as usize,
                encoder == ENCODER_RAW,
                flags & FLAG_SIZES_IN_BITS != 0,
                &mut track,
            )?;
        }
        if gap_bits > MAX_TRACK_BITS {
            return None;
        }
        // The exact contents of a gap do not matter for reading files.
        track.push_encoded(&vec![gap_value; gap_bits / 16], gap_bits / 2);
    }
    Some(track)
}

/// Read the pieces of one block, up to the zero byte that ends them.
fn read_stream(
    data: &[u8],
    mut offset: usize,
    raw: bool,
    sizes_in_bits: bool,
    track: &mut BitTrack,
) -> Option<()> {
    loop {
        let head = *data.get(offset)?;
        offset += 1;
        if head == 0 {
            return Some(());
        }
        let size_len = usize::from(head >> 5);
        let mut size = 0usize;
        for &byte in slice(data, offset, size_len)? {
            size = size.checked_mul(256)?.checked_add(usize::from(byte))?;
        }
        offset += size_len;
        let bits = if sizes_in_bits {
            size
        } else {
            size.checked_mul(8)?
        };
        if bits > MAX_TRACK_BITS || track.is_longer_than(MAX_TRACK_BITS) {
            return None;
        }

        const SYNC: u8 = 1;
        const DATA: u8 = 2;
        const GAP: u8 = 3;
        const RAW: u8 = 4;
        const WEAK: u8 = 5;
        let kind = head & 0x1F;
        if kind == WEAK {
            // Bits that read differently each time, which copy protection
            // uses. There is nothing stored for them.
            track.push_encoded(&vec![0; bits.div_ceil(8)], bits);
            continue;
        }
        let bytes = slice(data, offset, bits.div_ceil(8))?;
        offset += bytes.len();
        match kind {
            SYNC | RAW => track.push_raw(bytes, bits),
            DATA | GAP if raw => track.push_raw(bytes, bits),
            DATA | GAP => track.push_encoded(bytes, bits),
            _ => return None,
        }
    }
}
