//! IFF pictures: `ILBM`, and the `PBM` files of Deluxe Paint on the PC.

use super::iff;
use crate::bytes::{u16_at, u32_at};
use crate::error::MediaError;

/// Room for any real picture, but not for one with a damaged size.
pub(super) const MAX_PIXELS: usize = 1 << 25;

pub(super) const HOLD_AND_MODIFY: u32 = 0x800;
const EXTRA_HALF_BRITE: u32 = 0x80;

const MASK_PLANE: u8 = 1;
const COMPRESSION_NONE: u8 = 0;
const COMPRESSION_BYTE_RUN: u8 = 1;

pub type Colour = [u8; 3];

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Pixels,
}

pub enum Pixels {
    /// One byte for each pixel. The palette covers every value that occurs.
    Indexed {
        palette: Vec<Colour>,
        data: Vec<u8>,
    },
    True(Vec<Colour>),
}

struct Header {
    width: usize,
    height: usize,
    planes: usize,
    masking: u8,
    compression: u8,
}

/// Read an `ILBM` or `PBM` file.
pub fn read(file: &[u8]) -> Result<Picture, MediaError> {
    let chunky = iff::form_type(file) == Some(b"PBM ");
    let header = read_header(file)?;
    let body = iff::chunk(file, b"BODY").ok_or(MediaError::Missing {
        context: "picture data",
    })?;
    let colours: Vec<Colour> = iff::chunk(file, b"CMAP")
        .map(read_palette)
        .unwrap_or_default();
    let mode = iff::chunk(file, b"CAMG")
        .and_then(|chunk| u32_at(chunk, 0))
        .unwrap_or(0);
    let Header { width, height, .. } = header;

    if chunky {
        let row_size = width.next_multiple_of(2);
        let rows = read_rows(body, row_size, height, header.compression)?;
        let data: Vec<u8> = rows
            .chunks_exact(row_size)
            .flat_map(|row| &row[..width])
            .copied()
            .collect();
        return Ok(Picture {
            width,
            height,
            pixels: Pixels::Indexed {
                palette: fill_palette(colours, 8),
                data,
            },
        });
    }

    let row_size = width.div_ceil(16) * 2;
    let stored_planes = header.planes + usize::from(header.masking == MASK_PLANE);
    let rows = read_rows(body, row_size, height * stored_planes, header.compression)?;
    let values: Vec<u32> = rows
        .chunks_exact(row_size * stored_planes)
        .flat_map(|line| {
            (0..width).map(move |x| {
                (0..header.planes).fold(0, |value, plane| {
                    let byte = line[plane * row_size + x / 8];
                    value | u32::from(byte >> (7 - x % 8) & 1) << plane
                })
            })
        })
        .collect();

    Ok(from_values(
        &values,
        (width, height),
        header.planes,
        mode,
        colours,
    ))
}

/// Make a picture from the number that the planes give for each pixel.
pub(super) fn from_values(
    values: &[u32],
    (width, height): (usize, usize),
    planes: usize,
    mode: u32,
    colours: Vec<Colour>,
) -> Picture {
    let pixels = if planes == 24 {
        // The first eight planes are red.
        Pixels::True(
            values
                .iter()
                .map(|value| {
                    let [red, green, blue, _] = value.to_le_bytes();
                    [red, green, blue]
                })
                .collect(),
        )
    } else if mode & HOLD_AND_MODIFY != 0 && matches!(planes, 5..=8) {
        Pixels::True(hold_and_modify(values, width, planes, &colours))
    } else {
        let mut palette = colours;
        // Old files with six planes and 32 colours do not always say that
        // they use this mode.
        if planes == 6 && (mode & EXTRA_HALF_BRITE != 0 || palette.len() == 32) {
            palette.resize(32, [0; 3]);
            palette.extend_from_within(..);
            for colour in &mut palette[32..] {
                *colour = colour.map(|level| level / 2);
            }
        }
        Pixels::Indexed {
            palette: fill_palette(palette, planes),
            data: values.iter().map(|&value| value as u8).collect(),
        }
    };
    Picture {
        width,
        height,
        pixels,
    }
}

fn read_header(file: &[u8]) -> Result<Header, MediaError> {
    let chunk = iff::chunk(file, b"BMHD")
        .filter(|chunk| chunk.len() >= 11)
        .ok_or(MediaError::Missing {
            context: "picture header",
        })?;
    let header = Header {
        width: u16_at(chunk, 0).unwrap_or(0).into(),
        height: u16_at(chunk, 2).unwrap_or(0).into(),
        planes: chunk[8].into(),
        masking: chunk[9],
        compression: chunk[10],
    };
    let pixels = header.width * header.height;
    if pixels == 0 || pixels > MAX_PIXELS {
        return Err(MediaError::Invalid {
            context: "picture size",
        });
    }
    if !matches!(header.planes, 1..=8 | 24) {
        return Err(MediaError::Unsupported {
            feature: format!("a picture with {} planes", header.planes),
        });
    }
    Ok(header)
}

fn read_palette(chunk: &[u8]) -> Vec<Colour> {
    let mut palette: Vec<Colour> = chunk.as_chunks().0.to_vec();
    // Early programs left the low four bits empty, so white was F0F0F0.
    if palette.iter().flatten().all(|level| level & 0x0F == 0) {
        for level in palette.iter_mut().flatten() {
            *level |= *level >> 4;
        }
    }
    palette
}

/// Give every possible pixel value a colour. A picture without a palette
/// becomes shades of grey.
fn fill_palette(mut palette: Vec<Colour>, planes: usize) -> Vec<Colour> {
    let count = 1 << planes;
    if palette.is_empty() {
        return (0..count)
            .map(|index| [(index * 255 / (count - 1)) as u8; 3])
            .collect();
    }
    palette.resize(count, [0; 3]);
    palette
}

/// Each pixel takes a colour from the palette, or changes one component of the
/// pixel to its left.
fn hold_and_modify(values: &[u32], width: usize, planes: usize, palette: &[Colour]) -> Vec<Colour> {
    // With five planes, the control bit for red and green is missing.
    let bits = if planes > 6 { 6 } else { 4 };
    let background = palette.first().copied().unwrap_or_default();
    let mut pixels = Vec::with_capacity(values.len());
    for line in values.chunks(width) {
        let mut colour = background;
        for value in line {
            let low = value & ((1 << bits) - 1);
            // Repeat the highest bits below, so that the maximum is 255.
            let level = (low << (8 - bits) | low >> (2 * bits - 8)) as u8;
            match value >> bits {
                0 => colour = palette.get(low as usize).copied().unwrap_or_default(),
                1 => colour[2] = level,
                2 => colour[0] = level,
                _ => colour[1] = level,
            }
            pixels.push(colour);
        }
    }
    pixels
}

/// Read rows of bytes. If the data ends early, the rest are zero.
fn read_rows(
    body: &[u8],
    row_size: usize,
    count: usize,
    compression: u8,
) -> Result<Vec<u8>, MediaError> {
    let size = row_size * count;
    let mut rows = match compression {
        COMPRESSION_NONE => body[..body.len().min(size)].to_vec(),
        COMPRESSION_BYTE_RUN => unpack_byte_run(body, size),
        _ => {
            return Err(MediaError::Unsupported {
                feature: format!("picture compression {compression}"),
            })
        }
    };
    rows.resize(size, 0);
    Ok(rows)
}

fn unpack_byte_run(packed: &[u8], size: usize) -> Vec<u8> {
    let mut output = Vec::with_capacity(size);
    let mut input = packed;
    while let ([control, rest @ ..], true) = (input, output.len() < size) {
        input = rest;
        match *control as i8 {
            -128 => {}
            count @ 0.. => {
                let (literal, rest) = input.split_at((count as usize + 1).min(input.len()));
                output.extend(literal);
                input = rest;
            }
            count => {
                let Some((&byte, rest)) = input.split_first() else {
                    break;
                };
                output.resize(output.len() + usize::from(count.unsigned_abs()) + 1, byte);
                input = rest;
            }
        }
    }
    output.truncate(size);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = id.to_vec();
        chunk.extend((data.len() as u32).to_be_bytes());
        chunk.extend(data);
        chunk.resize(chunk.len().next_multiple_of(2), 0);
        chunk
    }

    fn file(size: (u16, u16), planes: u8, compression: u8, chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut header = Vec::new();
        header.extend(size.0.to_be_bytes());
        header.extend(size.1.to_be_bytes());
        header.extend([0, 0, 0, 0, planes, 0, compression, 0]);
        header.resize(20, 0);
        let mut contents = b"ILBM".to_vec();
        contents.extend(chunk(b"BMHD", &header));
        contents.extend(chunks.concat());
        chunk(b"FORM", &contents)
    }

    fn indexed(picture: Picture) -> (Vec<Colour>, Vec<u8>) {
        match picture.pixels {
            Pixels::Indexed { palette, data } => (palette, data),
            Pixels::True(_) => panic!("not indexed"),
        }
    }

    fn true_colour(picture: Picture) -> Vec<Colour> {
        match picture.pixels {
            Pixels::True(pixels) => pixels,
            Pixels::Indexed { .. } => panic!("indexed"),
        }
    }

    #[test]
    fn joins_planes() {
        let palette = chunk(
            b"CMAP",
            &[0, 0, 0, 0xF0, 0, 0, 0, 0xF0, 0, 0x10, 0x20, 0x30],
        );
        let body = chunk(b"BODY", &[0b0101_0000, 0, 0b0011_0000, 0]);
        let picture = read(&file((4, 1), 2, 0, &[palette, body])).unwrap();
        let (palette, data) = indexed(picture);
        assert_eq!(data, [0, 1, 2, 3]);
        assert_eq!(palette[1], [255, 0, 0]);
        assert_eq!(palette[3], [0x11, 0x22, 0x33]);
    }

    #[test]
    fn unpacks_byte_runs() {
        assert_eq!(
            unpack_byte_run(&[0x02, 1, 2, 3, 0x80, 0xFD, 9, 0x00, 7], 8),
            [1, 2, 3, 9, 9, 9, 9, 7]
        );
        // Cut short in a literal and in a run.
        assert_eq!(unpack_byte_run(&[0x05, 1], 8), [1]);
        assert_eq!(unpack_byte_run(&[0xFD], 8), [0; 0]);
    }

    #[test]
    fn half_brite_adds_darker_colours() {
        let palette = chunk(b"CMAP", &[0xFF; 96]);
        let body = chunk(b"BODY", &[0; 12]);
        let (palette, _) = indexed(read(&file((1, 1), 6, 0, &[palette, body])).unwrap());
        assert_eq!(
            (palette.len(), palette[31], palette[32]),
            (64, [255; 3], [127; 3])
        );
    }

    #[test]
    fn hold_and_modify_changes_one_component() {
        let mode = chunk(b"CAMG", &HOLD_AND_MODIFY.to_be_bytes());
        let palette = chunk(b"CMAP", &[0, 0, 0, 0x11, 0x22, 0x33]);
        // Colour 1, then red 15, green 8 and blue 0.
        let pixels = [0b00_0001u8, 0b10_1111, 0b11_1000, 0b01_0000];
        let mut body = Vec::new();
        for plane in 0..6 {
            let row = pixels.iter().fold(0, |row, p| row << 1 | p >> plane & 1);
            body.extend([row << 4, 0]);
        }
        let body = chunk(b"BODY", &body);
        assert_eq!(
            true_colour(read(&file((4, 1), 6, 0, &[mode, palette, body])).unwrap()),
            [
                [0x11, 0x22, 0x33],
                [0xFF, 0x22, 0x33],
                [0xFF, 0x88, 0x33],
                [0xFF, 0x88, 0x00]
            ]
        );
    }

    #[test]
    fn rejects_bad_files() {
        let body = chunk(b"BODY", &[]);
        assert!(read(&file((0, 1), 1, 0, std::slice::from_ref(&body))).is_err());
        assert!(read(&file((65535, 65535), 1, 0, std::slice::from_ref(&body))).is_err());
        assert!(read(&file((1, 1), 9, 0, std::slice::from_ref(&body))).is_err());
        assert!(read(&file((1, 1), 1, 7, &[body])).is_err());
        assert!(read(&file((1, 1), 1, 0, &[])).is_err());
        assert!(read(b"FORM\0\0\0\0ILBM").is_err());
    }
}
