//! Extended ADF, which UAE writes for disks that a plain ADF cannot hold.

use super::bits::BitTrack;
use super::sectors;
use crate::bytes::{slice, u16_at, u32_at};
use crate::error::DiskError;

pub const MAGIC: &[u8] = b"UAE-1ADF";

const HEADER: usize = 12;
const TRACK_HEADER: usize = 12;

const TYPE_SECTORS: u16 = 0;
const TYPE_RAW: u16 = 1;

pub fn read_tracks(image: &[u8]) -> Result<Vec<BitTrack>, DiskError> {
    let truncated = DiskError::Truncated {
        context: "the extended ADF",
    };
    let count = usize::from(u16_at(image, 10).ok_or(truncated.clone())?);
    let mut offset = HEADER + count * TRACK_HEADER;
    let mut tracks = Vec::with_capacity(count);
    for index in 0..count {
        let header =
            slice(image, HEADER + index * TRACK_HEADER, TRACK_HEADER).ok_or(truncated.clone())?;
        let field = |offset| u32_at(header, offset).map_or(0, |value| value as usize);
        let (length, bits) = (field(4), field(8));
        let data = slice(image, offset, length).ok_or(truncated.clone())?;
        offset += length;
        // The high byte is the number of extra revolutions.
        tracks.push(match u16_at(header, 2).map(|kind| kind & 0xFF) {
            Some(TYPE_SECTORS) => sectors::encode_track(index, data),
            Some(TYPE_RAW) => BitTrack::from_raw(data, bits),
            _ => {
                return Err(DiskError::Invalid {
                    context: "extended ADF track type",
                })
            }
        });
    }
    Ok(tracks)
}
