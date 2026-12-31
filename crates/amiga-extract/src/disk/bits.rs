//! Tracks as the disk drive sees them.

/// The word that starts a sector. It has a missing clock bit, so it cannot
/// occur inside encoded data.
const SYNC: u32 = 0x4489_4489;

const DATA_BITS: u32 = 0x5555_5555;

/// The bits on a track, clock bits included.
///
/// In MFM a clock bit goes before every data bit. It is 1 only between two
/// data bits that are both 0.
#[derive(Debug, Clone, Default)]
pub struct BitTrack {
    bytes: Vec<u8>,
    len: usize,
}

impl BitTrack {
    /// The first `len` bits of `bytes`.
    pub fn from_raw(bytes: &[u8], len: usize) -> Self {
        BitTrack {
            bytes: bytes.to_vec(),
            len: len.min(bytes.len() * 8),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_longer_than(&self, bits: usize) -> bool {
        self.len > bits
    }

    fn bit(&self, position: usize) -> u32 {
        let byte = self.bytes[position / 8];
        u32::from(byte >> (7 - position % 8)) & 1
    }

    fn push(&mut self, bit: u32) {
        if self.len.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit != 0 {
            self.bytes[self.len / 8] |= 0x80 >> (self.len % 8);
        }
        self.len += 1;
    }

    /// Add bits as they are.
    pub fn push_raw(&mut self, bytes: &[u8], count: usize) {
        for index in 0..count.min(bytes.len() * 8) {
            self.push(u32::from(bytes[index / 8] >> (7 - index % 8)) & 1);
        }
    }

    /// Add `count` bits of data, with a clock bit before each.
    pub fn push_encoded(&mut self, bytes: &[u8], count: usize) {
        for index in 0..count.min(bytes.len() * 8) {
            let data = u32::from(bytes[index / 8] >> (7 - index % 8)) & 1;
            let previous = match self.len {
                0 => 0,
                len => self.bit(len - 1),
            };
            self.push(u32::from(previous == 0 && data == 0));
            self.push(data);
        }
    }

    /// The positions just after each sync mark.
    pub fn after_syncs(&self) -> Vec<usize> {
        let mut found = Vec::new();
        let mut window = 0u32;
        for position in 0..self.len {
            window = window << 1 | self.bit(position);
            if window == SYNC {
                found.push(position + 1);
            }
        }
        found
    }

    /// Read longwords from `position`, which can go past the end and round to
    /// the start, because a track is a circle.
    pub fn longwords(&self, position: usize, count: usize) -> Vec<u32> {
        let mut position = position % self.len.max(1);
        let mut longwords = Vec::with_capacity(count);
        for _ in 0..count {
            let mut value = 0;
            for _ in 0..32 {
                value = value << 1 | self.bit(position);
                position += 1;
                if position == self.len {
                    position = 0;
                }
            }
            longwords.push(value);
        }
        longwords
    }
}

/// Join the odd and even data bits of a longword, which are stored apart.
pub fn join(odd: u32, even: u32) -> u32 {
    (odd & DATA_BITS) << 1 | (even & DATA_BITS)
}

/// The checksum of an AmigaDOS sector, taken over the encoded longwords.
pub fn xor_checksum(encoded: &[u32]) -> u32 {
    encoded.iter().fold(0, |sum, value| sum ^ value) & DATA_BITS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_clock_bits() {
        // The usual gap byte. Its first clock bit depends on the bit before.
        let mut track = BitTrack::default();
        track.push_encoded(&[0x00, 0xFF, 0x00], 24);
        assert_eq!(track.bytes, [0xAA, 0xAA, 0x55, 0x55, 0x2A, 0xAA]);
    }

    #[test]
    fn finds_a_sync_at_any_bit_and_reads_round_the_end() {
        let mut track = BitTrack::default();
        track.push_raw(&[0b1010_0000], 3);
        track.push_raw(&SYNC.to_be_bytes(), 32);
        track.push_raw(&[0x12, 0x34], 16);
        assert_eq!(track.after_syncs(), [35]);
        let expected = 0x1234_0000 | (0b101 << 13) | (SYNC >> 19);
        assert_eq!(track.longwords(35, 1), [expected]);
    }
}
