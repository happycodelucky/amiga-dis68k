//! Reading big-endian values that may be out of range.

/// The `len` bytes at `offset`, or `None` if they are not all there.
pub fn slice(data: &[u8], offset: usize, len: usize) -> Option<&[u8]> {
    data.get(offset..offset.checked_add(len)?)
}

pub fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = slice(data, offset, 2)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

pub fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = slice(data, offset, 4)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// Text in the Amiga's character set, which is Latin-1.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}
