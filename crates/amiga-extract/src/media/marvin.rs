//! The pictures of Marvin's Marvellous Adventure.
//!
//! They have no header, so the size of a file tells what it is. All have 64
//! colours, in a file with the extension `.pal` or before the picture.

use super::picture::{Colour, Picture, Pixels};
use crate::bytes::u16_at;

const PLANES: usize = 6;
const PALETTE_SIZE: usize = (1 << PLANES) * 4;

struct Layout {
    width: usize,
    height: usize,
    /// Do the planes take turns after each line, or after the whole picture?
    interleaved: bool,
}

impl Layout {
    const fn new(width: usize, height: usize, interleaved: bool) -> Self {
        Self {
            width,
            height,
            interleaved,
        }
    }

    const fn size(&self) -> usize {
        self.width / 8 * self.height * PLANES
    }
}

/// The `.fbb64` files: scenery, objects, and the scenery of one level.
const SHEETS: [Layout; 3] = [
    Layout::new(320, 400, true),
    Layout::new(384, 359, true),
    Layout::new(448, 256, false),
];
/// The pictures between levels, which are among the `.dat` files.
const SCENE: Layout = Layout::new(288, 208, true);
/// Colours 3 to 5, which objects have in every level.
const OBJECT_COLOURS: [Colour; 3] = [[0x31, 0x50, 0], [0x62, 0x8F, 0], [0x8F, 0xDF, 0]];

/// Could this be a sheet of scenery or objects?
pub fn is_sheet(data: &[u8]) -> bool {
    SHEETS.iter().any(|layout| layout.size() == data.len())
}

/// Draw a sheet of scenery or objects.
pub fn read_sheet(data: &[u8], palette: Vec<Colour>) -> Option<Picture> {
    let layout = SHEETS.iter().find(|layout| layout.size() == data.len())?;
    Some(draw(layout, data, palette))
}

/// Read a picture that starts with its palette, or return `None` if this is
/// something else.
pub fn read_scene(data: &[u8]) -> Option<Picture> {
    let (palette, bitmap) = data.split_at_checked(PALETTE_SIZE)?;
    (bitmap.len() == SCENE.size()).then_some(())?;
    Some(draw(&SCENE, bitmap, read_palette(palette)?))
}

/// The name, without an extension, of the palette for a sheet. Objects use the
/// colours of the scenery with the same number.
pub fn palette_name(sheet: &str) -> String {
    let number = sheet.trim_start_matches(|letter: char| !letter.is_ascii_digit());
    format!("block{number}")
}

/// Read the palette for a sheet, or return `None` if it does not suit it. The
/// numbers of the files are not enough: `block04.pal` is not for `objects04`.
pub fn read_palette_for(sheet: &str, data: &[u8]) -> Option<Vec<Colour>> {
    let palette = read_palette(data)?;
    let has_objects = sheet.to_ascii_lowercase().starts_with("objects");
    (!has_objects || palette[3..6] == OBJECT_COLOURS).then_some(palette)
}

/// Read 64 colours of 24 bits. Each is two words as the hardware takes them:
/// the high digits of red, green and blue, and then the low ones.
fn read_palette(data: &[u8]) -> Option<Vec<Colour>> {
    if data.len() != PALETTE_SIZE {
        return None;
    }
    (0..1 << PLANES)
        .map(|index| {
            let high = u16_at(data, index * 4)?;
            let low = u16_at(data, index * 4 + 2)?;
            if high > 0x0FFF || low > 0x0FFF {
                return None;
            }
            Some([8, 4, 0].map(|shift| {
                let digit = |word: u16| (word >> shift & 0x0F) as u8;
                digit(high) << 4 | digit(low)
            }))
        })
        .collect()
}

/// The bitmap must have the size of the layout.
fn draw(layout: &Layout, bitmap: &[u8], palette: Vec<Colour>) -> Picture {
    let &Layout { width, height, .. } = layout;
    let row = width / 8;
    let (next_line, next_plane) = if layout.interleaved {
        (row * PLANES, row)
    } else {
        (row, row * height)
    };
    let data = (0..width * height)
        .map(|index| {
            let (x, y) = (index % width, index / width);
            (0..PLANES).fold(0, |value, plane| {
                let byte = bitmap[y * next_line + plane * next_plane + x / 8];
                value | (byte >> (7 - x % 8) & 1) << plane
            })
        })
        .collect();
    Picture {
        width,
        height,
        pixels: Pixels::Indexed { palette, data },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(picture: &Picture) -> Vec<(usize, u8)> {
        let Pixels::Indexed { data, .. } = &picture.pixels else {
            panic!("not indexed");
        };
        let set = data.iter().copied().enumerate();
        set.filter(|&(_, pixel)| pixel != 0).collect()
    }

    #[test]
    fn draws_both_layouts() {
        // The first byte of the second line, in the last plane.
        let mut sheet = vec![0; 96_000];
        sheet[40 * PLANES + 40 * 5] = 0x80;
        let picture = read_sheet(&sheet, vec![[0; 3]; 64]).unwrap();
        assert_eq!((picture.width, picture.height), (320, 400));
        assert_eq!(pixels(&picture), [(320, 32)]);

        let mut sheet = vec![0; 86_016];
        sheet[56 * 256 * 5 + 56] = 0x80;
        let picture = read_sheet(&sheet, vec![[0; 3]; 64]).unwrap();
        assert_eq!((picture.width, picture.height), (448, 256));
        assert_eq!(pixels(&picture), [(448, 32)]);
    }

    #[test]
    fn reads_scenes_with_their_colours() {
        let mut scene = vec![0; 45_184];
        scene[4..8].copy_from_slice(&[0x0F, 0x80, 0x01, 0x23]);
        let picture = read_scene(&scene).unwrap();
        assert_eq!((picture.width, picture.height), (288, 208));
        let Pixels::Indexed { palette, .. } = &picture.pixels else {
            panic!("not indexed");
        };
        assert_eq!(palette[1], [0xF1, 0x82, 0x03]);
        // The right size, but not a palette.
        assert!(read_scene(&[0xFF; 45_184]).is_none());
    }

    #[test]
    fn checks_the_palette_of_objects() {
        let mut data = [0; 256];
        assert!(read_palette_for("block04", &data).is_some());
        assert!(read_palette_for("objects04", &data).is_none());
        data[12..24].copy_from_slice(&[3, 0x50, 1, 0, 6, 0x80, 2, 0xF0, 8, 0xD0, 0xF, 0xF0]);
        assert!(read_palette_for("objects04", &data).is_some());
        assert!(read_palette_for("Objects04", &data).is_some());
    }

    #[test]
    fn ignores_other_files() {
        assert!(read_scene(&[]).is_none());
        assert!(read_sheet(&[0; 100], Vec::new()).is_none());
        assert!(read_palette(&[0; 64]).is_none());
        assert_eq!(palette_name("objects01"), "block01");
        assert_eq!(palette_name("objects"), "block");
    }
}
