//! Writes PNG files.
//!
//! Pictures keep their palette, so the pixel values are those of the original.

use super::cycling::{Frame, TICKS_PER_SECOND};
use super::deflate::compress;
use super::picture::{Colour, Picture, Pixels};
use crate::crc::Crc32;

const COLOUR_TRUE: u8 = 2;
const COLOUR_INDEXED: u8 = 3;

pub fn write(picture: &Picture) -> Vec<u8> {
    write_still(picture, &[])
}

/// Write a picture whose colour 0 is transparent. This has no effect if it does
/// not have a palette.
pub fn write_sprite(picture: &Picture) -> Vec<u8> {
    write_still(picture, &[0])
}

/// `opacity` is for the first colours of the palette. The others are opaque.
fn write_still(picture: &Picture, opacity: &[u8]) -> Vec<u8> {
    let (depth, colour_type, rows) = match &picture.pixels {
        Pixels::Indexed { palette, data } => {
            let depth = bit_depth(palette.len());
            (depth, COLOUR_INDEXED, rows(data, picture.width, depth))
        }
        Pixels::True(pixels) => (8, COLOUR_TRUE, true_rows(pixels, picture.width)),
    };
    let mut file = start(picture, depth, colour_type);
    if let Pixels::Indexed { palette, .. } = &picture.pixels {
        add_chunk(&mut file, b"PLTE", &palette.concat());
        if !opacity.is_empty() {
            add_chunk(&mut file, b"tRNS", opacity);
        }
    }
    add_chunk(&mut file, b"IDAT", &compress(&rows));
    add_chunk(&mut file, b"IEND", &[]);
    file
}

/// Write an animated PNG that repeats for ever. The first frame must be the
/// picture itself, which is what a program without support for animation shows.
///
/// All frames share one palette, so each one has other pixel values instead.
pub fn write_animation(picture: &Picture, frames: &[Frame]) -> Option<Vec<u8>> {
    let Pixels::Indexed { palette, data } = &picture.pixels else {
        return None;
    };
    let depth = bit_depth(palette.len());
    let mut file = start(picture, depth, COLOUR_INDEXED);
    let mut control = (frames.len() as u32).to_be_bytes().to_vec();
    control.extend([0; 4]);
    add_chunk(&mut file, b"acTL", &control);
    add_chunk(&mut file, b"PLTE", &palette.concat());

    let mut sequence = 0u32;
    let mut before = None;
    for frame in frames {
        let area = match before {
            None => Area {
                x: 0,
                y: 0,
                width: picture.width,
                height: picture.height,
            },
            Some(before) => changed_area(data, picture.width, |value| {
                let colour = |frame: &Frame| palette.get(usize::from(frame.colours[value]));
                colour(before) != colour(frame)
            }),
        };
        let mut control = sequence.to_be_bytes().to_vec();
        for value in [area.width, area.height, area.x, area.y] {
            control.extend((value as u32).to_be_bytes());
        }
        control.extend(frame.ticks.to_be_bytes());
        control.extend(TICKS_PER_SECOND.to_be_bytes());
        // Leave this frame for the next, and replace what is below it.
        control.extend([0, 0]);
        add_chunk(&mut file, b"fcTL", &control);
        sequence += 1;

        let pixels: Vec<u8> = data
            .chunks(picture.width)
            .skip(area.y)
            .take(area.height)
            .flat_map(|line| &line[area.x..area.x + area.width])
            .map(|&value| frame.colours[usize::from(value)])
            .collect();
        let stream = compress(&rows(&pixels, area.width, depth));
        if before.is_none() {
            add_chunk(&mut file, b"IDAT", &stream);
        } else {
            let mut contents = sequence.to_be_bytes().to_vec();
            contents.extend(stream);
            add_chunk(&mut file, b"fdAT", &contents);
            sequence += 1;
        }
        before = Some(frame);
    }
    add_chunk(&mut file, b"IEND", &[]);
    Some(file)
}

struct Area {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

/// The smallest rectangle with all pixels whose value has changed. A frame
/// needs at least one pixel, so it is never empty.
fn changed_area(data: &[u8], width: usize, has_changed: impl Fn(usize) -> bool) -> Area {
    let changed: [bool; 256] = std::array::from_fn(has_changed);
    let (mut left, mut right, mut top, mut bottom) = (width, 0, None, 0);
    for (y, line) in data.chunks(width).enumerate() {
        let is_changed = |&value: &u8| changed[usize::from(value)];
        let Some(first) = line.iter().position(is_changed) else {
            continue;
        };
        let last = line.iter().rposition(is_changed).unwrap_or(first);
        left = left.min(first);
        right = right.max(last);
        top.get_or_insert(y);
        bottom = y;
    }
    let Some(top) = top else {
        return Area {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
    };
    Area {
        x: left,
        y: top,
        width: right - left + 1,
        height: bottom - top + 1,
    }
}

fn start(picture: &Picture, depth: u8, colour_type: u8) -> Vec<u8> {
    let mut header = Vec::new();
    header.extend((picture.width as u32).to_be_bytes());
    header.extend((picture.height as u32).to_be_bytes());
    header.extend([depth, colour_type, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1A\n".to_vec();
    add_chunk(&mut file, b"IHDR", &header);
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

/// Rows of pixels, each after a byte that says it has no filter.
fn rows(data: &[u8], width: usize, depth: u8) -> Vec<u8> {
    let per_byte = usize::from(8 / depth);
    let mut rows = Vec::new();
    for line in data.chunks(width) {
        rows.push(0);
        rows.extend(line.chunks(per_byte).map(|pixels| {
            (0..per_byte).fold(0u8, |byte, index| {
                // A shift by 8 happens only with one pixel in a byte.
                let pixel = pixels.get(index).copied().unwrap_or(0);
                byte.checked_shl(depth.into()).unwrap_or(0) | pixel
            })
        }));
    }
    rows
}

fn true_rows(pixels: &[Colour], width: usize) -> Vec<u8> {
    let mut rows = Vec::new();
    for line in pixels.chunks(width) {
        rows.push(0);
        rows.extend(line.iter().flatten());
    }
    rows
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
        let data = [1, 2, 3, 4, 5, 6];
        assert_eq!(rows(&data, 3, 4), [0, 0x12, 0x30, 0, 0x45, 0x60]);
        assert_eq!(rows(&data, 3, 8), [0, 1, 2, 3, 0, 4, 5, 6]);
    }

    /// The names and contents of the chunks.
    fn chunks(file: &[u8]) -> Vec<(&[u8], &[u8])> {
        let mut chunks = Vec::new();
        let mut rest = &file[8..];
        while let Some((size, after)) = rest.split_first_chunk() {
            let size = u32::from_be_bytes(*size) as usize;
            chunks.push((&after[..4], &after[4..4 + size]));
            rest = &after[size + 8..];
        }
        chunks
    }

    #[test]
    fn writes_a_still() {
        let picture = Picture {
            width: 1,
            height: 1,
            pixels: Pixels::True(vec![[1, 2, 3]]),
        };
        let file = write(&picture);
        let expected: [(&[u8], &[u8]); 3] = [
            (b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]),
            (b"IDAT", &compress(&[0, 1, 2, 3])),
            (b"IEND", &[]),
        ];
        assert_eq!(chunks(&file), expected);
        assert!(file.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
    }

    #[test]
    fn makes_the_first_colour_of_a_sprite_transparent() {
        let picture = Picture {
            width: 2,
            height: 1,
            pixels: Pixels::Indexed {
                palette: vec![[9; 3], [1; 3]],
                data: vec![0, 1],
            },
        };
        let [still, sprite] = [write(&picture), write_sprite(&picture)];
        let (still, mut sprite) = (chunks(&still), chunks(&sprite));
        // It has to be between the palette and the pixels.
        assert_eq!(sprite.remove(2), (&b"tRNS"[..], &[0][..]));
        assert_eq!(sprite, still);
    }

    #[test]
    fn writes_only_what_changes() {
        // Colours 1 and 2 change places.
        let picture = Picture {
            width: 4,
            height: 3,
            pixels: Pixels::Indexed {
                palette: vec![[0; 3], [1; 3], [2; 3], [3; 3]],
                data: vec![0, 0, 0, 3, 0, 1, 2, 3, 0, 0, 0, 3],
            },
        };
        let mut colours = std::array::from_fn(|index| index as u8);
        let first = Frame { colours, ticks: 6 };
        colours.swap(1, 2);
        let file = write_animation(&picture, &[first, Frame { colours, ticks: 9 }]).unwrap();
        let still = write(&picture);
        let (still, chunks) = (chunks(&still), chunks(&file));
        let names: Vec<_> = chunks.iter().map(|&(name, _)| name).collect();
        assert_eq!(
            names.concat(),
            b"IHDRacTLPLTEfcTLIDATfcTLfdATIEND",
            "{names:?}"
        );
        assert_eq!(chunks[1].1, [0, 0, 0, 2, 0, 0, 0, 0]);
        assert_eq!(chunks[4], still[2]);
        // Two pixels at (1, 1) for 9/60 of a second.
        let control = [1, 2, 1, 1, 1].map(u32::to_be_bytes).concat();
        assert_eq!(chunks[5].1, [&control[..], &[0, 9, 0, 60, 0, 0]].concat());
        assert_eq!(chunks[6].1[..4], [0, 0, 0, 2]);
        assert_eq!(chunks[6].1[4..], compress(&[0, 0b1001_0000]));
    }
}
