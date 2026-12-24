//! Writes PNG files.
//!
//! Pictures keep their palette, so the pixel values are those of the original.
//! The data is not compressed, which PNG allows. That keeps this short, and
//! Amiga pictures are small.

use super::picture::{Picture, Pixels};
use crate::crc::Crc32;

const COLOUR_TRUE: u8 = 2;
const COLOUR_INDEXED: u8 = 3;
/// The most that fits in one uncompressed block.
const BLOCK_SIZE: usize = 0xFFFF;

pub fn write(picture: &Picture) -> Vec<u8> {
    let (depth, colour_type) = match &picture.pixels {
        Pixels::Indexed { palette, .. } => (bit_depth(palette.len()), COLOUR_INDEXED),
        Pixels::True(_) => (8, COLOUR_TRUE),
    };
    let mut header = Vec::new();
    header.extend((picture.width as u32).to_be_bytes());
    header.extend((picture.height as u32).to_be_bytes());
    header.extend([depth, colour_type, 0, 0, 0]);

    let mut file = b"\x89PNG\r\n\x1A\n".to_vec();
    add_chunk(&mut file, b"IHDR", &header);
    if let Pixels::Indexed { palette, .. } = &picture.pixels {
        add_chunk(&mut file, b"PLTE", &palette.concat());
    }
    add_chunk(&mut file, b"IDAT", &store(&rows(picture, depth)));
    add_chunk(&mut file, b"IEND", &[]);
    file
}

/// The fewest bits that PNG allows for this many colours.
fn bit_depth(colours: usize) -> u8 {
    match colours {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    }
}

/// The rows of the picture, each after a byte that says it has no filter.
fn rows(picture: &Picture, depth: u8) -> Vec<u8> {
    let mut rows = Vec::new();
    match &picture.pixels {
        Pixels::Indexed { data, .. } => {
            let per_byte = usize::from(8 / depth);
            for line in data.chunks(picture.width) {
                rows.push(0);
                rows.extend(line.chunks(per_byte).map(|pixels| {
                    (0..per_byte).fold(0u8, |byte, index| {
                        // A shift by 8 happens only with one pixel in a byte.
                        let pixel = pixels.get(index).copied().unwrap_or(0);
                        byte.checked_shl(depth.into()).unwrap_or(0) | pixel
                    })
                }));
            }
        }
        Pixels::True(pixels) => {
            for line in pixels.chunks(picture.width) {
                rows.push(0);
                rows.extend(line.iter().flatten());
            }
        }
    }
    rows
}

/// Wrap data as a zlib stream without compressing it.
fn store(data: &[u8]) -> Vec<u8> {
    let mut stream = vec![0x78, 0x01];
    let mut blocks = data.chunks(BLOCK_SIZE).peekable();
    while let Some(block) = blocks.next() {
        let size = block.len() as u16;
        stream.push(u8::from(blocks.peek().is_none()));
        stream.extend(size.to_le_bytes());
        stream.extend((!size).to_le_bytes());
        stream.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    stream.extend((b << 16 | a).to_be_bytes());
    stream
}

fn add_chunk(file: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    file.extend((data.len() as u32).to_be_bytes());
    file.extend(id);
    file.extend(data);
    file.extend(Crc32::new().add(id).add(data).finish().to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_pixels() {
        let picture = Picture {
            width: 3,
            height: 2,
            pixels: Pixels::Indexed {
                palette: vec![[0; 3]; 16],
                data: vec![1, 2, 3, 4, 5, 6],
            },
        };
        assert_eq!(rows(&picture, 4), [0, 0x12, 0x30, 0, 0x45, 0x60]);
        assert_eq!(rows(&picture, 8), [0, 1, 2, 3, 0, 4, 5, 6]);
    }

    #[test]
    fn matches_a_known_file() {
        // One black pixel, as zlib and libpng write it at level 0.
        let picture = Picture {
            width: 1,
            height: 1,
            pixels: Pixels::True(vec![[0; 3]]),
        };
        let file = write(&picture);
        let data = [
            0x78, 0x01, 0x01, 0x04, 0x00, 0xFB, 0xFF, 0, 0, 0, 0, 0x00, 0x04, 0x00, 0x01,
        ];
        let start = file.windows(4).position(|id| id == b"IDAT").unwrap() + 4;
        assert_eq!(file[start..start + data.len()], data);
        assert!(file.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
    }
}
