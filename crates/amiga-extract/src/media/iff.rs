//! The container format shared by Amiga pictures and sounds.

use crate::bytes::{slice, u32_at};

/// The type of an IFF file, such as `ILBM`.
pub fn form_type(data: &[u8]) -> Option<&[u8]> {
    data.starts_with(b"FORM").then(|| slice(data, 8, 4))?
}

/// The chunks of an IFF file. One that is cut short has the data that is left.
pub fn chunks(data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut offset = 12;
    std::iter::from_fn(move || {
        let id = slice(data, offset, 4)?;
        let size = u32_at(data, offset + 4)? as usize;
        let start = offset + 8;
        let end = start.saturating_add(size).min(data.len());
        // Chunks start at even offsets.
        offset = end + (size & 1);
        Some((id, &data[start..end]))
    })
}

/// The first chunk with this name.
pub fn chunk<'a>(data: &'a [u8], wanted: &[u8; 4]) -> Option<&'a [u8]> {
    chunks(data).find_map(|(id, contents)| (id == wanted).then_some(contents))
}
