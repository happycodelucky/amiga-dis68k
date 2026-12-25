//! Compresses data as a zlib stream, for PNG.
//!
//! It uses only the codes that are fixed in the format and looks for a match in
//! one place. That is far from the smallest result, but simple.

const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const WINDOW: usize = 1 << 15;
const HASH_BITS: u32 = 15;
const END_OF_BLOCK: u16 = 256;

pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits {
        bytes: vec![0x78, 0x01],
        ..Bits::default()
    };
    // The last block, with fixed codes.
    bits.add(0b011, 3);

    // Where three bytes with this hash were last, plus one.
    let mut last = vec![0; 1 << HASH_BITS];
    let mut position = 0;
    while position < data.len() {
        let earlier = remember(&mut last, data, position);
        let length = earlier
            .filter(|earlier| position - earlier <= WINDOW)
            .map_or(0, |earlier| {
                let pairs = data[position..].iter().zip(&data[earlier..]);
                pairs.take(MAX_MATCH).take_while(|(a, b)| a == b).count()
            });
        match earlier {
            Some(earlier) if length >= MIN_MATCH => {
                bits.add_match(length, position - earlier);
                for skipped in position + 1..position + length {
                    remember(&mut last, data, skipped);
                }
                position += length;
            }
            _ => {
                bits.add_symbol(data[position].into());
                position += 1;
            }
        }
    }
    bits.add_symbol(END_OF_BLOCK);
    let mut stream = bits.finish();
    stream.extend(adler32(data).to_be_bytes());
    stream
}

/// Note a position, and return the one before it that probably starts with the
/// same bytes.
fn remember(last: &mut [usize], data: &[u8], position: usize) -> Option<usize> {
    let &[a, b, c] = data.get(position..position + MIN_MATCH)? else {
        return None;
    };
    let hash = u32::from_le_bytes([a, b, c, 0]).wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS);
    std::mem::replace(&mut last[hash as usize], position + 1).checked_sub(1)
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

/// Bits from the lowest of each byte to the highest.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    pending: u32,
    count: u32,
}

impl Bits {
    fn add(&mut self, value: u32, count: u32) {
        self.pending |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.bytes.push(self.pending as u8);
            self.pending >>= 8;
            self.count -= 8;
        }
    }

    /// Codes start with their highest bit, unlike other values.
    fn add_code(&mut self, code: u16, count: u32) {
        self.add((code.reverse_bits() >> (16 - count)).into(), count);
    }

    /// A byte, the end of the block, or the class of a length.
    fn add_symbol(&mut self, symbol: u16) {
        match symbol {
            0..=143 => self.add_code(0x30 + symbol, 8),
            144..=255 => self.add_code(0x190 + symbol - 144, 9),
            256..=279 => self.add_code(symbol - 256, 7),
            _ => self.add_code(0xC0 + symbol - 280, 8),
        }
    }

    fn add_match(&mut self, length: usize, distance: usize) {
        if length == MAX_MATCH {
            self.add_symbol(285);
        } else {
            let (class, extra, count) = classify(length - MIN_MATCH, 4);
            self.add_symbol(257 + class);
            self.add(extra, count);
        }
        let (class, extra, count) = classify(distance - 1, 2);
        self.add_code(class, 5);
        self.add(extra, count);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.bytes.push(self.pending as u8);
        }
        self.bytes
    }
}

/// Lengths and distances have a class and extra bits. The first classes hold
/// one value, and then the size doubles after each `group` of them. Return the
/// class, the extra bits and their number.
fn classify(value: usize, group: usize) -> (u16, u32, u32) {
    if value < group {
        return (value as u16, 0, 0);
    }
    let count = value.ilog2() - group.ilog2();
    let class = count as usize * group + (value >> count);
    (class as u16, (value & ((1 << count) - 1)) as u32, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decompress what `compress` writes.
    fn decompress(stream: &[u8]) -> Vec<u8> {
        let mut position = 16;
        let mut bit = || {
            let bit = stream[position / 8] >> (position % 8) & 1;
            position += 1;
            usize::from(bit)
        };
        assert_eq!([bit(), bit(), bit()], [1, 1, 0]);
        let mut output = Vec::new();
        loop {
            let mut code = (0..7).fold(0, |code, _| code << 1 | bit());
            let symbol = if code < 0x18 {
                256 + code
            } else {
                code = code << 1 | bit();
                match code {
                    0x30..=0xBF => code - 0x30,
                    0xC0..=0xC7 => 280 + code - 0xC0,
                    _ => 144 + (code << 1 | bit()) - 0x190,
                }
            };
            let value = |bit: &mut dyn FnMut() -> usize, class: usize, group: usize| {
                if class < group {
                    return class;
                }
                let count = class / group - 1;
                let extra = (0..count).fold(0, |extra, index| extra | bit() << index);
                ((group + class % group) << count) + extra
            };
            match symbol {
                0..=255 => output.push(symbol as u8),
                256 => break,
                _ => {
                    let length = match symbol {
                        285 => MAX_MATCH,
                        _ => value(&mut bit, symbol - 257, 4) + MIN_MATCH,
                    };
                    let class = (0..5).fold(0, |code, _| code << 1 | bit());
                    let start = output.len() - value(&mut bit, class, 2) - 1;
                    for index in start..start + length {
                        output.push(output[index]);
                    }
                }
            }
        }
        let end = position.div_ceil(8);
        assert_eq!(stream[end..], adler32(&output).to_be_bytes());
        output
    }

    #[test]
    fn matches_zlib() {
        // With the same fixed codes, and nothing that repeats.
        assert_eq!(
            compress(b"Amiga\xFF"),
            [0x78, 0x01, 0x73, 0xCC, 0xCD, 0x4C, 0x4F, 0xFC, 0x0F, 0x00, 0x08, 0x47, 0x02, 0xDF],
        );
    }

    #[test]
    fn restores_the_data() {
        let mut state = 1u32;
        let mut noise = |count: usize, values: u32| -> Vec<u8> {
            let numbers = std::iter::repeat_with(|| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (state >> 16) % values
            });
            numbers.take(count).map(|value| value as u8).collect()
        };
        let far = [noise(300, 256), vec![7; WINDOW - 300], noise(9, 256)].concat();
        for data in [
            vec![],
            vec![0; 2],
            vec![9; 100_000],
            noise(50_000, 256),
            noise(50_000, 3),
            // Repeats at the greatest distance, and one more.
            [far.clone(), far.clone()].concat(),
            [&far[..WINDOW], &far[..WINDOW]].concat(),
        ] {
            assert_eq!(decompress(&compress(&data)), data);
        }
    }

    #[test]
    fn makes_pictures_smaller() {
        assert!(compress(&[1; 10_000]).len() < 100);
    }
}
