/// The CRC-32 used by both IPF and PNG.
#[derive(Clone, Copy)]
pub struct Crc32(u32);

impl Crc32 {
    pub fn new() -> Self {
        Crc32(!0)
    }

    pub fn add(mut self, data: &[u8]) -> Self {
        for &byte in data {
            self.0 ^= u32::from(byte);
            for _ in 0..8 {
                let carry = self.0 & 1 != 0;
                self.0 >>= 1;
                if carry {
                    self.0 ^= 0xEDB8_8320;
                }
            }
        }
        self
    }

    pub fn finish(self) -> u32 {
        !self.0
    }
}

/// CRC-16/ARC, used by RNC.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            let carry = crc & 1 != 0;
            crc >>= 1;
            if carry {
                crc ^= 0xA001;
            }
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_check_values() {
        assert_eq!(Crc32::new().add(b"123456789").finish(), 0xCBF4_3926);
        assert_eq!(crc16(b"123456789"), 0xBB3D);
    }
}
