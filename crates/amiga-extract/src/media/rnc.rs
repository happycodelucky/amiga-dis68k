//! RNC ProPack, a compressor that many games used.
//!
//! The data alternates between literal bytes and copies of earlier output.
//! Lengths and distances are Huffman coded and read from 16-bit little-endian
//! words, lowest bit first. Literal bytes sit between those words.

use crate::bytes::{slice, u16_at, u32_at};
use crate::crc::crc16;
use crate::error::MediaError;

const HEADER: usize = 18;
const METHOD_HUFFMAN: u8 = 1;
/// Larger than the memory of any Amiga these files were made for.
const MAX_SIZE: usize = 16 << 20;

/// Is this an RNC file of any kind?
pub fn is_rnc(data: &[u8]) -> bool {
    data.len() >= HEADER && data.starts_with(b"RNC") && matches!(data[3], 1 | 2)
}

/// Decompress an RNC file, and check the result.
pub fn unpack(data: &[u8]) -> Result<Vec<u8>, MediaError> {
    if !is_rnc(data) {
        return Err(MediaError::Missing {
            context: "RNC header",
        });
    }
    if data[3] != METHOD_HUFFMAN {
        return Err(MediaError::Unsupported {
            feature: format!("RNC method {}", data[3]),
        });
    }
    let truncated = MediaError::Truncated {
        context: "the compressed data",
    };
    let long = |offset| u32_at(data, offset).map_or(0, |value| value as usize);
    let size = long(4);
    let packed = slice(data, HEADER, long(8)).ok_or(truncated.clone())?;
    if u16_at(data, 14) != Some(crc16(packed)) {
        return Err(MediaError::BadChecksum {
            context: "the compressed data",
        });
    }
    if size > MAX_SIZE {
        return Err(MediaError::Invalid {
            context: "uncompressed size",
        });
    }
    let unpacked = decode(packed, size).ok_or(MediaError::Invalid {
        context: "compressed data",
    })?;
    if u16_at(data, 12) != Some(crc16(&unpacked)) {
        return Err(MediaError::BadChecksum {
            context: "the uncompressed data",
        });
    }
    Ok(unpacked)
}

fn decode(packed: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut input = Input {
        data: packed,
        offset: 0,
        buffer: 0,
        available: 0,
    };
    // Whether the file is locked or needs a key.
    input.bits(2)?;

    let mut output = Vec::with_capacity(size);
    while output.len() < size {
        let literals = Codes::read(&mut input)?;
        let distances = Codes::read(&mut input)?;
        let lengths = Codes::read(&mut input)?;
        let count = input.bits(16)?;
        for index in 0..count {
            let literal = literals.value(&mut input)?;
            output.extend(slice(packed, input.offset, literal)?);
            input.offset += literal;
            // The last part of a block has no copy.
            if index + 1 < count {
                let distance = distances.value(&mut input)? + 1;
                let length = lengths.value(&mut input)? + 2;
                let start = output.len().checked_sub(distance)?;
                // The copy can overlap the bytes that it adds.
                for source in start..start + length {
                    output.push(output[source]);
                }
            }
            if output.len() > size {
                return None;
            }
        }
        if count == 0 {
            return None;
        }
    }
    Some(output)
}

struct Input<'a> {
    data: &'a [u8],
    offset: usize,
    buffer: u32,
    available: u32,
}

impl Input<'_> {
    /// Read up to 16 bits. A damaged table can ask for more.
    fn bits(&mut self, count: u32) -> Option<usize> {
        if count > 16 {
            return None;
        }
        if self.available < count {
            // The last word can be cut short.
            let rest = self.data.get(self.offset..)?;
            let low = *rest.first()?;
            let high = rest.get(1).copied().unwrap_or(0);
            self.buffer |= u32::from(u16::from_le_bytes([low, high])) << self.available;
            self.available += 16;
            self.offset += rest.len().min(2);
        }
        let value = self.buffer & ((1 << count) - 1);
        self.buffer >>= count;
        self.available -= count;
        Some(value as usize)
    }
}

/// A Huffman table. Each code stands for the number of bits in a value.
struct Codes {
    /// The length of the code, the code, and the number of bits.
    codes: Vec<(u32, u32, u32)>,
}

impl Codes {
    fn read(input: &mut Input) -> Option<Self> {
        let count = input.bits(5)?;
        let mut lengths = Vec::with_capacity(count);
        for _ in 0..count {
            lengths.push(input.bits(4)? as u32);
        }
        let mut codes = Vec::with_capacity(count);
        let mut code = 0;
        for length in 1..16 {
            for (value, _) in lengths.iter().enumerate().filter(|(_, &l)| l == length) {
                codes.push((length, code, value as u32));
                code += 1;
            }
            code <<= 1;
        }
        Some(Codes { codes })
    }

    fn value(&self, input: &mut Input) -> Option<usize> {
        // A file with no copies, or no literals, has empty tables.
        if self.codes.is_empty() {
            return Some(0);
        }
        let mut code = 0;
        let mut length = 0;
        for &(code_length, wanted, bits) in &self.codes {
            while length < code_length {
                code = code << 1 | input.bits(1)? as u32;
                length += 1;
            }
            if code == wanted {
                return match bits {
                    0 | 1 => Some(bits as usize),
                    // The highest bit is always 1, so it is not stored.
                    _ => Some(1 << (bits - 1) | input.bits(bits - 1)?),
                };
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: u32, packed: &[u8], unpacked: &[u8]) -> Vec<u8> {
        let mut file = b"RNC\x01".to_vec();
        file.extend(size.to_be_bytes());
        file.extend((packed.len() as u32).to_be_bytes());
        file.extend(crc16(unpacked).to_be_bytes());
        file.extend(crc16(packed).to_be_bytes());
        file.extend([0, 1]);
        file.extend(packed);
        file
    }

    /// Writes bits in the order that [`Input`] reads them.
    #[derive(Default)]
    struct Writer(Vec<bool>);

    impl Writer {
        fn bits(&mut self, value: u32, count: u32) -> &mut Self {
            self.0
                .extend((0..count).map(|bit| value.checked_shr(bit).unwrap_or(0) & 1 != 0));
            self
        }

        fn words(&self) -> Vec<u8> {
            self.0
                .chunks(16)
                .flat_map(|word| {
                    let value = word
                        .iter()
                        .enumerate()
                        .fold(0u16, |value, (bit, &set)| value | u16::from(set) << bit);
                    value.to_le_bytes()
                })
                .collect()
        }
    }

    /// "abcabcabc!" as three literals, a copy of six bytes and a literal.
    fn example() -> Vec<u8> {
        let mut bits = Writer::default();
        bits.bits(0, 2);
        // Literal counts: values of 1 bit have code 0 and of 2 bits code 1.
        bits.bits(3, 5).bits(0, 4).bits(1, 4).bits(1, 4);
        // Distances: only values of 2 bits.
        bits.bits(3, 5).bits(0, 4).bits(0, 4).bits(1, 4);
        // Lengths: only values of 3 bits.
        bits.bits(4, 5).bits(0, 4).bits(0, 4).bits(0, 4).bits(1, 4);
        bits.bits(2, 16);
        // Three literals. These bits end in the fifth word.
        bits.bits(1, 1).bits(1, 1);
        assert!((65..=80).contains(&bits.0.len()));
        // Distance 2 + 1 and length 4 + 2, then one literal.
        bits.bits(0, 1).bits(0, 1).bits(0, 1).bits(0, 2).bits(0, 1);
        let words = bits.words();
        assert_eq!(words.len(), 12);
        // The sixth word is not read until after the first literals.
        [&words[..10], b"abc", &words[10..], b"!"].concat()
    }

    #[test]
    fn unpacks_literals_and_copies() {
        let unpacked = b"abcabcabc!";
        assert_eq!(unpack(&file(10, &example(), unpacked)).unwrap(), unpacked);
    }

    #[test]
    fn the_last_word_can_be_one_byte() {
        let mut bits = Writer::default();
        bits.bits(0, 2);
        // Literal counts of 0 and 1, and the same distances and lengths.
        for _ in 0..3 {
            bits.bits(2, 5).bits(1, 4).bits(1, 4);
        }
        bits.bits(4, 16);
        // One literal, then three copies with no literals between them. The
        // last literal count, also 0, is in the fifth word.
        bits.bits(1, 1);
        for _ in 0..3 {
            bits.bits(0, 1).bits(0, 1).bits(0, 1);
        }
        let words = bits.words();
        assert_eq!((bits.0.len(), words.len(), words[9]), (67, 10, 0));
        // The literal goes after the fourth word. Leave out the final zero.
        let packed = [&words[..8], b"a", &words[8..9]].concat();
        assert_eq!(unpack(&file(7, &packed, b"aaaaaaa")).unwrap(), b"aaaaaaa");
    }

    #[test]
    fn a_table_with_impossible_lengths_is_an_error() {
        let mut bits = Writer::default();
        // Literal counts of 30 bits.
        bits.bits(0, 2).bits(31, 5).bits(0, 120).bits(1, 4);
        bits.bits(0, 10).bits(1, 16).bits(0, 64);
        assert!(unpack(&file(5, &bits.words(), b"")).is_err());
    }

    #[test]
    fn detects_damage() {
        let mut damaged = file(10, &example(), b"abcabcabc!");
        *damaged.last_mut().unwrap() ^= 1;
        assert!(matches!(
            unpack(&damaged),
            Err(MediaError::BadChecksum { .. })
        ));
        assert!(unpack(&file(10, &[], b"")).is_err());
        assert!(unpack(&file(u32::MAX, &example(), b"abcabcabc!")).is_err());
    }
}
