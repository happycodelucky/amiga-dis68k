//! IFF sounds, `8SVX`.

use super::iff;
use super::wav::Sound;
use crate::bytes::{u16_at, u32_at};
use crate::error::MediaError;

const COMPRESSION_NONE: u8 = 0;
const COMPRESSION_FIBONACCI: u8 = 1;

const CHANNELS_STEREO: u32 = 6;

/// How much each half of a byte adds to the last sample.
const FIBONACCI: [i8; 16] = [-34, -21, -13, -8, -5, -3, -2, -1, 0, 1, 2, 3, 5, 8, 13, 21];

/// Read an `8SVX` file.
///
/// An instrument can have the same sound at several pitches, each an octave
/// below the last. Those come back in the order of the file.
pub fn read(file: &[u8]) -> Result<Vec<Sound>, MediaError> {
    let header = iff::chunk(file, b"VHDR")
        .filter(|chunk| chunk.len() >= 16)
        .ok_or(MediaError::Missing {
            context: "sound header",
        })?;
    let body = iff::chunk(file, b"BODY").ok_or(MediaError::Missing {
        context: "sound data",
    })?;
    let field = |offset| u32_at(header, offset).map_or(0, |value| value as usize);
    let (once, repeated) = (field(0), field(4));
    let rate = u32::from(u16_at(header, 12).unwrap_or(0));
    let octaves = header[14];
    let compression = header[15];
    if rate == 0 {
        return Err(MediaError::Invalid {
            context: "sample rate",
        });
    }

    let stereo = iff::chunk(file, b"CHAN").and_then(|chunk| u32_at(chunk, 0));
    let channels: Vec<&[u8]> = if stereo == Some(CHANNELS_STEREO) {
        let (left, right) = body.split_at(body.len() / 2);
        vec![left, right]
    } else {
        vec![body]
    };
    let channels: Vec<Vec<u8>> = match compression {
        COMPRESSION_NONE => channels.iter().map(|data| data.to_vec()).collect(),
        COMPRESSION_FIBONACCI => channels.iter().map(|data| unpack(data)).collect(),
        _ => {
            return Err(MediaError::Unsupported {
                feature: format!("sound compression {compression}"),
            })
        }
    };

    let length = channels.iter().map(Vec::len).min().unwrap_or(0);
    if octaves <= 1 {
        // The body is the whole sound, whatever the header says.
        return Ok(vec![Sound {
            rate,
            channels,
            repeat: (repeated > 0).then_some((once, once.saturating_add(repeated))),
        }]);
    }
    let mut sounds = Vec::new();
    let mut start = 0;
    for octave in 0..u32::from(octaves) {
        let scale = |samples: usize| samples.saturating_mul(2usize.saturating_pow(octave));
        let (once, repeated) = (scale(once), scale(repeated));
        let end = once
            .saturating_add(repeated)
            .saturating_add(start)
            .min(length);
        if start == end {
            break;
        }
        sounds.push(Sound {
            rate,
            channels: channels.iter().map(|c| c[start..end].to_vec()).collect(),
            repeat: (repeated > 0).then_some((once, once.saturating_add(repeated))),
        });
        start = end;
    }
    Ok(sounds)
}

/// The first byte is unused, and the second is the starting value.
fn unpack(packed: &[u8]) -> Vec<u8> {
    let [_, start, deltas @ ..] = packed else {
        return Vec::new();
    };
    let mut value = *start;
    let mut samples = Vec::with_capacity(deltas.len() * 2);
    for &pair in deltas {
        for index in [pair >> 4, pair & 0x0F] {
            value = value.wrapping_add_signed(FIBONACCI[usize::from(index)]);
            samples.push(value);
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(once: u32, repeated: u32, octaves: u8, compression: u8, body: &[u8]) -> Vec<u8> {
        let mut file = b"FORM\0\0\0\x008SVXVHDR\0\0\0\x14".to_vec();
        file.extend(once.to_be_bytes());
        file.extend(repeated.to_be_bytes());
        file.extend(0u32.to_be_bytes());
        file.extend(8000u16.to_be_bytes());
        file.extend([octaves, compression, 0, 1, 0, 0]);
        file.extend(b"BODY");
        file.extend((body.len() as u32).to_be_bytes());
        file.extend(body);
        file
    }

    #[test]
    fn reads_one_sound() {
        let sounds = read(&file(1, 2, 1, 0, &[1, 2, 3])).unwrap();
        let expected = Sound {
            rate: 8000,
            channels: vec![vec![1, 2, 3]],
            repeat: Some((1, 3)),
        };
        assert_eq!(sounds, [expected]);
    }

    #[test]
    fn separates_octaves() {
        let sounds = read(&file(1, 1, 2, 0, &[1, 2, 3, 4, 5, 6])).unwrap();
        let samples: Vec<_> = sounds.iter().map(|s| s.channels[0].clone()).collect();
        assert_eq!(samples, [vec![1, 2], vec![3, 4, 5, 6]]);
        assert_eq!(sounds[1].repeat, Some((2, 4)));
    }

    #[test]
    fn unpacks_deltas() {
        let sounds = read(&file(4, 0, 1, 1, &[0, 10, 0x8F, 0x70])).unwrap();
        assert_eq!(sounds[0].channels[0], [10, 31, 30, 252]);
    }

    #[test]
    fn rejects_bad_files() {
        assert!(read(&file(1, 0, 1, 9, &[0])).is_err());
        assert!(read(b"FORM\0\0\0\x008SVX").is_err());
    }
}
