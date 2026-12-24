//! Screens stored without a header, as in Sensible Software's games.
//!
//! The file is the palette, as the hardware takes it, and then each bitplane
//! in turn. The size shows how many planes there are.

use super::picture::{Picture, Pixels};
use crate::bytes::u16_at;

const WIDTH: usize = 320;
const ROW_SIZE: usize = WIDTH / 8;
/// NTSC and PAL screens. Some files have a line too many.
const HEIGHTS: [usize; 3] = [200, 256, 257];

/// Read a screen, or return `None` if this is something else.
pub fn read(data: &[u8]) -> Option<Picture> {
    let (planes, height) = [4, 5].into_iter().find_map(|planes| {
        let bitmap = data.len().checked_sub(2 << planes)?;
        let height = bitmap / (ROW_SIZE * planes);
        (HEIGHTS.contains(&height) && bitmap % (ROW_SIZE * planes) == 0).then_some((planes, height))
    })?;
    let colours = 1usize << planes;
    let mut palette = Vec::with_capacity(colours);
    for index in 0..colours {
        let [high, low] = u16_at(data, index * 2)?.to_be_bytes();
        if high > 0x0F {
            return None;
        }
        // Repeat each digit, so that the brightest is 255.
        palette.push([high, low >> 4, low & 0x0F].map(|level| level * 0x11));
    }
    let bitmap = &data[colours * 2..];
    let pixels = (0..height * WIDTH)
        .map(|index| {
            (0..planes).fold(0, |value, plane| {
                let byte = bitmap[plane * height * ROW_SIZE + index / 8];
                value | (byte >> (7 - index % 8) & 1) << plane
            })
        })
        .collect();
    Some(Picture {
        width: WIDTH,
        height,
        pixels: Pixels::Indexed {
            palette,
            data: pixels,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_planes_one_after_another() {
        let mut data = vec![0; 32 + 4 * 256 * ROW_SIZE];
        data[2..4].copy_from_slice(&[0x0F, 0x80]);
        // The second pixel of the second line, in planes 0 and 3.
        data[32 + ROW_SIZE] = 0x40;
        data[32 + 3 * 256 * ROW_SIZE + ROW_SIZE] = 0x40;
        let picture = read(&data).unwrap();
        assert_eq!(picture.height, 256);
        let Pixels::Indexed { palette, data } = picture.pixels else {
            panic!("not indexed");
        };
        assert_eq!(palette[1], [255, 0x88, 0]);
        assert_eq!((data[WIDTH + 1], data[WIDTH + 2]), (9, 0));
    }

    #[test]
    fn ignores_other_files() {
        assert!(read(&[]).is_none());
        assert!(read(&[0; 1000]).is_none());
        // The right size, but not a palette.
        assert!(read(&[0xFF; 32 + 4 * 256 * ROW_SIZE]).is_none());
    }
}
