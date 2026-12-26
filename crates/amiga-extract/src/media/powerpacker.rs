//! PowerPacker, a compressor that many programs could read.
//!
//! The data is read from its end, and the output is filled from its end, so
//! that a file could be decompressed over itself. It alternates between runs
//! of literal bytes and copies of the output that comes later.

use crate::bytes::u32_at;
use crate::error::MediaError;

const MAGIC: &[u8] = b"PP20";
/// Marvin's Marvellous Adventure has its own header, with the size of the rest
/// of the file.
const MARVIN_MAGIC: &[u8] = b"TITS";
/// The number of bits in the distance of short, medium and long copies.
const DISTANCE_BITS: usize = 4;
/// The size of the output in three bytes, and how many bits to skip.
const TRAILER: usize = 4;

/// The distance bits, and the data after them.
fn split(file: &[u8]) -> Option<(&[u8], &[u8])> {
    let rest = if file.starts_with(MAGIC) {
        &file[MAGIC.len()..]
    } else if file.starts_with(MARVIN_MAGIC) && u32_at(file, 4)? as usize == file.len() - 4 {
        &file[8..]
    } else {
        return None;
    };
    (rest.len() >= DISTANCE_BITS + TRAILER).then(|| rest.split_at(DISTANCE_BITS))
}

/// Is this file compressed with PowerPacker?
pub fn is_powerpacker(file: &[u8]) -> bool {
    split(file).is_some()
}

/// Decompress a file.
pub fn unpack(file: &[u8]) -> Result<Vec<u8>, MediaError> {
    let (distance_bits, data) = split(file).ok_or(MediaError::Missing {
        context: "PowerPacker header",
    })?;
    decode(distance_bits, data).ok_or(MediaError::Invalid {
        context: "compressed data",
    })
}

fn decode(distance_bits: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (packed, trailer) = data.split_at(data.len() - TRAILER);
    let [high, middle, low, skip] = *trailer.as_array()?;
    let size = u32::from_be_bytes([0, high, middle, low]) as usize;
    let mut input = Input {
        data: packed,
        position: skip.into(),
    };

    let mut output = vec![0; size];
    // Everything from here on is done.
    let mut start = size;
    while start > 0 {
        if input.bits(1)? == 0 {
            let count = 1 + input.sum(2)?;
            for _ in 0..count {
                start = start.checked_sub(1)?;
                output[start] = input.bits(8)? as u8;
            }
            if start == 0 {
                break;
            }
        }
        let kind = input.bits(2)?;
        let mut length = kind + 2;
        let distance = if kind == 3 {
            let short = input.bits(1)? == 0;
            let distance = input.bits(if short { 7 } else { distance_bits[3] })?;
            length += input.sum(3)?;
            distance
        } else {
            input.bits(distance_bits[kind])?
        };
        // The copy can overlap the bytes that it adds.
        for _ in 0..length {
            start = start.checked_sub(1)?;
            output[start] = *output.get(start + distance + 1)?;
        }
    }
    Some(output)
}

struct Input<'a> {
    data: &'a [u8],
    /// The number of bits read, from the lowest bit of the last byte.
    position: usize,
}

impl Input<'_> {
    /// The first bit is the highest of the value. A damaged file can ask for
    /// too many.
    fn bits(&mut self, count: u8) -> Option<usize> {
        if count > 16 {
            return None;
        }
        let mut value = 0;
        for _ in 0..count {
            let index = self.data.len().checked_sub(self.position / 8 + 1)?;
            let bit = self.data[index] >> (self.position % 8) & 1;
            value = value << 1 | usize::from(bit);
            self.position += 1;
        }
        Some(value)
    }

    /// Add values up to the first that does not have every bit set.
    fn sum(&mut self, bits: u8) -> Option<usize> {
        let mut sum = 0;
        loop {
            let value = self.bits(bits)?;
            sum += value;
            if value != (1 << bits) - 1 {
                return Some(sum);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pack values, each with its number of bits.
    fn pack(magic: &[u8], size: u8, values: &[(usize, usize)]) -> Vec<u8> {
        let mut bits: Vec<bool> = values
            .iter()
            .flat_map(|&(value, count)| (0..count).rev().map(move |bit| value >> bit & 1 != 0))
            .collect();
        let skip = bits.len().next_multiple_of(32) - bits.len();
        bits.splice(0..0, vec![true; skip]);
        let mut file = magic.to_vec();
        file.extend([9, 10, 12, 13]);
        file.extend(bits.chunks(8).rev().map(|byte| {
            byte.iter()
                .rev()
                .fold(0, |value, &bit| value << 1 | u8::from(bit))
        }));
        file.extend([0, 0, size, skip as u8]);
        file
    }

    /// `xyabcabc…`, with 14 letters after `xy`.
    const VALUES: [(usize, usize); 14] = [
        // Three literals, from the last.
        (0, 1),
        (2, 2),
        (b'b' as usize, 8),
        (b'a' as usize, 8),
        (b'c' as usize, 8),
        // Copy 4 bytes from a distance of 3, with 12 bits.
        (2, 2),
        (2, 12),
        // Copy 7 from the same distance, with 7 bits.
        (1, 1),
        (3, 2),
        (0, 1),
        (2, 7),
        (2, 3),
        // Literals that end the file.
        (0, 1),
        (1, 2),
    ];

    fn values() -> Vec<(usize, usize)> {
        let mut values = VALUES.to_vec();
        values.extend([(b'y' as usize, 8), (b'x' as usize, 8)]);
        values
    }

    #[test]
    fn unpacks_literals_and_copies() {
        let file = pack(MAGIC, 16, &values());
        assert!(is_powerpacker(&file));
        assert_eq!(unpack(&file).unwrap(), b"xyabcabcabcabcab"[..].to_vec());
    }

    #[test]
    fn unpacks_the_header_of_marvin() {
        let mut file = pack(b"TITS\0\0\0\0", 16, &values());
        // Without the right size it is something else.
        assert!(!is_powerpacker(&file));
        file[7] = file.len() as u8 - 4;
        assert_eq!(unpack(&file).unwrap().len(), 16);
    }

    #[test]
    fn rejects_damaged_files() {
        let file = pack(MAGIC, 16, &values());
        // Too much output for the data, and too little.
        for size in [15, 200] {
            let mut file = file.clone();
            let end = file.len();
            file[end - 2] = size;
            assert!(unpack(&file).is_err());
        }
        // A copy from after the end.
        assert!(unpack(&pack(MAGIC, 4, &[(1, 1), (0, 2), (0, 9)])).is_err());
        for length in 0..file.len() {
            let _ = unpack(&file[..length]);
        }
        assert!(unpack(b"PP20").is_err());
    }
}
