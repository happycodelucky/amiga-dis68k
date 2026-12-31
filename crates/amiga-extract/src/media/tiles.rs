//! The map tiles of Cannon Fodder.
//!
//! A `.blk` file has tiles of 16 by 16 pixels, each as four bitplanes. The
//! colours are in a `.pal` file. A `.map` file starts with the names of two
//! sets of tiles, which both use the colours of the first.

use super::picture::{Colour, Picture, Pixels};
use crate::bytes::{latin1, u16_at};

const TILE: usize = 16;
const PLANES: usize = 4;
const PLANE_SIZE: usize = TILE * TILE / 8;
const TILE_SIZE: usize = PLANE_SIZE * PLANES;
const COLOURS: usize = 1 << PLANES;
/// The tiles were drawn on a screen of this width.
const COLUMNS: usize = 20;

const MAP_MAGIC: &[u8] = b"cfed";
const MAP_MAGIC_OFFSET: usize = 80;
const MAP_NAME: usize = 16;

/// The names of the two sets of tiles that a map uses.
pub fn map_tiles(map: &[u8]) -> Option<[String; 2]> {
    let magic = map.get(MAP_MAGIC_OFFSET..)?;
    if !magic.starts_with(MAP_MAGIC) {
        return None;
    }
    Some([0, MAP_NAME].map(|start| {
        let field = &map[start..start + MAP_NAME];
        latin1(field.split(|&byte| byte == 0).next().unwrap_or(field))
    }))
}

/// Read a palette of 16 colours.
pub fn read_palette(data: &[u8]) -> Option<Vec<Colour>> {
    if data.len() != COLOURS * 2 {
        return None;
    }
    (0..COLOURS)
        .map(|index| Some(hardware_colour(u16_at(data, index * 2)?)))
        .collect()
}

/// Repeat each digit of a 12-bit colour, so that the brightest is 255.
pub fn hardware_colour(value: u16) -> Colour {
    let [high, low] = value.to_be_bytes();
    [high & 0x0F, low >> 4, low & 0x0F].map(|level| level * 0x11)
}

/// Could this be a file of tiles? They have no header.
pub fn is_tiles(data: &[u8]) -> bool {
    !data.is_empty() && data.len().is_multiple_of(TILE_SIZE)
}

/// Draw all the tiles next to each other, or return `None` if this is
/// something else.
pub fn read(data: &[u8], palette: Vec<Colour>) -> Option<Picture> {
    if !is_tiles(data) {
        return None;
    }
    let tiles = data.as_chunks::<TILE_SIZE>().0;
    let width = COLUMNS * TILE;
    let height = tiles.len().div_ceil(COLUMNS) * TILE;
    let mut pixels = vec![0; width * height];
    for (index, tile) in tiles.iter().enumerate() {
        let left = index % COLUMNS * TILE;
        let top = index / COLUMNS * TILE;
        for y in 0..TILE {
            for x in 0..TILE {
                pixels[(top + y) * width + left + x] = (0..PLANES).fold(0, |value, plane| {
                    let byte = tile[plane * PLANE_SIZE + y * 2 + x / 8];
                    value | (byte >> (7 - x % 8) & 1) << plane
                });
            }
        }
    }
    Some(Picture {
        width,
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
    fn draws_tiles_in_rows() {
        let mut data = vec![0; TILE_SIZE * 21];
        // The last pixel of the second line of the last tile, in planes 0
        // and 3. That tile is alone in the second row.
        let tile = &mut data[TILE_SIZE * 20..];
        tile[3] = 1;
        tile[PLANE_SIZE * 3 + 3] = 1;
        let picture = read(&data, vec![[0; 3]; 16]).unwrap();
        assert_eq!((picture.width, picture.height), (320, 32));
        let Pixels::Indexed { data, .. } = picture.pixels else {
            panic!("not indexed");
        };
        assert_eq!(
            data.iter().position(|&pixel| pixel != 0),
            Some(17 * 320 + 15)
        );
        assert_eq!(data[17 * 320 + 15], 9);
    }

    #[test]
    fn ignores_other_files() {
        assert!(read(&[], Vec::new()).is_none());
        assert!(read(&[0; 100], Vec::new()).is_none());
        assert!(map_tiles(&[0; 100]).is_none());
        assert!(map_tiles(b"cfed").is_none());
        assert!(read_palette(&[0; 16]).is_none());
    }
}
