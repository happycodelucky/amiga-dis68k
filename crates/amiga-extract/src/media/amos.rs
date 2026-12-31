//! Memory banks of AMOS: sprites, icons, compressed pictures and samples.
//!
//! AMOS is a BASIC for games. Its programs keep pictures and sounds in banks,
//! and each starts with a name for its kind.

use super::picture::{self, Colour, Picture, MAX_PIXELS};
use super::tiles::hardware_colour;
use super::wav::Sound;
use crate::bytes::{slice, u16_at, u32_at};
use crate::error::MediaError;

/// Sprites and icons. A count, the images and then 32 colours.
const SPRITES: &[u8] = b"AmSp";
const ICONS: &[u8] = b"AmIc";
/// Any other bank. The kind is in the header.
const BANK: &[u8] = b"AmBk";
const BANK_KIND: usize = 12;
const BANK_HEADER: usize = 20;
/// Several banks, and a program that can have banks after it.
const COLLECTIONS: [&[u8]; 2] = [b"AmBs", b"AMOS"];

const IMAGE_HEADER: usize = 10;
const COLOURS: usize = 32;

/// A compressed picture can start with the screen it was on, which has the
/// colours. There are several versions of both headers.
const SCREEN_MAGIC: [u32; 3] = [0x1203_1990, 0x0003_1990, 0x1203_0090];
const PICTURE_MAGIC: [u32; 2] = [0x0607_1963, 0x0607_0063];
const SCREEN_MODE: usize = 20;
const SCREEN_COLOURS: usize = 26;
const SCREEN_HEADER: usize = SCREEN_COLOURS + COLOURS * 2;
const PICTURE_HEADER: usize = 24;

const SAMPLE_HEADER: usize = 14;

/// What a bank holds.
pub enum Bank {
    /// Images whose colour 0 is transparent, numbered from one. Empty ones are
    /// left out.
    Sprites(Vec<(usize, Image)>),
    /// The same, but nothing is transparent.
    Icons(Vec<(usize, Image)>),
    Picture(Image),
    Sounds(Vec<Sound>),
}

/// An image that does not have its final colours yet, because programs for AGA
/// keep better ones in another file.
pub struct Image {
    width: usize,
    height: usize,
    planes: usize,
    mode: u32,
    /// The colour number of each pixel.
    values: Vec<u32>,
    colours: Vec<Colour>,
}

impl Image {
    /// Draw the image with its own colours, or with others if they suit it.
    pub fn draw(&self, others: Option<&[Colour]>) -> Picture {
        let colours = others.filter(|colours| self.suits(colours));
        picture::from_values(
            &self.values,
            (self.width, self.height),
            self.planes,
            self.mode,
            colours.unwrap_or(&self.colours).to_vec(),
        )
    }

    /// Are there colours for every pixel? With six planes, 32 are enough: the
    /// others are the same at half the brightness.
    fn suits(&self, colours: &[Colour]) -> bool {
        let is_half_brite = self.planes == 6 && colours.len() == COLOURS;
        self.mode & picture::HOLD_AND_MODIFY == 0
            && (colours.len() >= 1 << self.planes || is_half_brite)
    }
}

/// Is this file from AMOS?
pub fn is_amos(data: &[u8]) -> bool {
    let is_picture = |magic| SCREEN_MAGIC.contains(&magic) || PICTURE_MAGIC.contains(&magic);
    ([SPRITES, ICONS, BANK].iter().chain(&COLLECTIONS)).any(|start| data.starts_with(start))
        || u32_at(data, 0).is_some_and(is_picture)
}

/// Read a bank, or a compressed picture that was saved without its bank.
/// Returns `None` for other files and other kinds of bank.
pub fn read(data: &[u8]) -> Result<Option<Bank>, MediaError> {
    if data.starts_with(SPRITES) {
        return read_images(data).map(|images| Some(Bank::Sprites(images)));
    }
    if data.starts_with(ICONS) {
        return read_images(data).map(|images| Some(Bank::Icons(images)));
    }
    if !is_amos(data) || COLLECTIONS.iter().any(|start| data.starts_with(start)) {
        return Ok(None);
    }
    if !data.starts_with(BANK) {
        return read_picture(data).map(|picture| Some(Bank::Picture(picture)));
    }
    let contents = data.get(BANK_HEADER..).unwrap_or_default();
    match slice(data, BANK_KIND, 8) {
        Some(b"Pac.Pic.") => read_picture(contents).map(|picture| Some(Bank::Picture(picture))),
        Some(b"Samples ") => read_samples(contents).map(|sounds| Some(Bank::Sounds(sounds))),
        _ => Ok(None),
    }
}

fn read_images(data: &[u8]) -> Result<Vec<(usize, Image)>, MediaError> {
    const TRUNCATED: MediaError = MediaError::Truncated {
        context: "an AMOS image",
    };
    let count = u16_at(data, 4).ok_or(TRUNCATED)?;
    let mut offset = 6;
    let mut images = Vec::new();
    for number in 1..=usize::from(count) {
        // The other fields are the hot spot, which is the point of the image
        // that goes to the position of the sprite.
        let field = |index: usize| u16_at(data, offset + index * 2).map(usize::from);
        let [Some(words), Some(height), Some(planes)] = [0, 1, 2].map(field) else {
            return Err(TRUNCATED);
        };
        offset += IMAGE_HEADER;
        if [words, height, planes].contains(&0) {
            continue;
        }
        check_size([words * 2, height], planes)?;
        let plane_size = words * 2 * height;
        let bitmap = slice(data, offset, plane_size * planes).ok_or(TRUNCATED)?;
        offset += bitmap.len();
        images.push((
            number,
            Image {
                width: words * 16,
                height,
                planes,
                mode: 0,
                values: read_planes(bitmap, plane_size),
                colours: Vec::new(),
            },
        ));
    }
    let colours = read_colours(data, offset).ok_or(MediaError::Truncated {
        context: "the colours of AMOS images",
    })?;
    for (_, image) in &mut images {
        image.colours.clone_from(&colours);
    }
    Ok(images)
}

fn read_picture(data: &[u8]) -> Result<Image, MediaError> {
    const TRUNCATED: MediaError = MediaError::Truncated {
        context: "an AMOS picture",
    };
    let magic = u32_at(data, 0).ok_or(TRUNCATED)?;
    let (mode, colours, data) = if SCREEN_MAGIC.contains(&magic) {
        let mode = u16_at(data, SCREEN_MODE).ok_or(TRUNCATED)?;
        let colours = read_colours(data, SCREEN_COLOURS).ok_or(TRUNCATED)?;
        (mode.into(), colours, &data[SCREEN_HEADER..])
    } else {
        (0, Vec::new(), data)
    };
    if !u32_at(data, 0).is_some_and(|magic| PICTURE_MAGIC.contains(&magic)) {
        return Err(MediaError::Missing {
            context: "header of the AMOS picture",
        });
    }
    let field = |offset| u16_at(data, offset).map(usize::from).ok_or(TRUNCATED);
    // The picture is divided into bands, which are compressed column by column.
    let [row_size, bands, band_height, planes] = [field(8)?, field(10)?, field(12)?, field(14)?];
    let part = |offset| {
        let start = u32_at(data, offset).ok_or(TRUNCATED)?;
        data.get(start as usize..).ok_or(TRUNCATED)
    };
    let mut bytes = Bytes {
        bytes: data.get(PICTURE_HEADER..).ok_or(TRUNCATED)?,
        flags: part(16)?,
        flags_of_flags: part(20)?,
        count: 0,
        position: 0,
        flags_position: 0,
    };

    check_size([row_size, bands, band_height], planes)?;
    let height = bands * band_height;
    let plane_size = row_size * height;
    // One byte is enough for 64, so this also limits what a small file can use.
    if (plane_size * planes).div_ceil(64) > bytes.flags_of_flags.len() {
        return Err(TRUNCATED);
    }
    let mut bitmap = vec![0; plane_size * planes];
    for plane in bitmap.chunks_exact_mut(plane_size) {
        for band in plane.chunks_exact_mut(row_size * band_height) {
            for column in 0..row_size {
                for byte in band[column..].iter_mut().step_by(row_size) {
                    *byte = bytes.next().ok_or(TRUNCATED)?;
                }
            }
        }
    }
    Ok(Image {
        width: row_size * 8,
        height,
        planes,
        mode,
        values: read_planes(&bitmap, plane_size),
        colours,
    })
}

/// The bytes of a compressed picture. A flag for each says if it is a new one
/// or the same as the last. The bytes that hold eight flags are compressed in
/// the same way.
struct Bytes<'a> {
    bytes: &'a [u8],
    flags: &'a [u8],
    flags_of_flags: &'a [u8],
    count: usize,
    position: usize,
    flags_position: usize,
}

impl Iterator for Bytes<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        let flag = |flags: &[u8], index: usize| {
            let byte = flags.get(index / 8)?;
            Some(usize::from(byte >> (7 - index % 8) & 1))
        };
        if self.count.is_multiple_of(8) {
            self.flags_position += flag(self.flags_of_flags, self.count / 8)?;
        }
        let flags = self.flags.get(self.flags_position..)?;
        self.position += flag(flags, self.count % 8)?;
        self.count += 1;
        self.bytes.get(self.position).copied()
    }
}

fn read_samples(contents: &[u8]) -> Result<Vec<Sound>, MediaError> {
    const TRUNCATED: MediaError = MediaError::Truncated {
        context: "an AMOS sample",
    };
    let count = u16_at(contents, 0).ok_or(TRUNCATED)?;
    let read_sample = |index| {
        let start = u32_at(contents, 2 + usize::from(index) * 4).ok_or(TRUNCATED)?;
        // It starts with a name of eight letters.
        let sample = contents.get(start as usize..).ok_or(TRUNCATED)?;
        let rate = u16_at(sample, 8).ok_or(TRUNCATED)?;
        let length = u32_at(sample, 10).ok_or(TRUNCATED)?;
        let samples = slice(sample, SAMPLE_HEADER, length as usize).ok_or(TRUNCATED)?;
        if rate == 0 {
            return Err(MediaError::Invalid {
                context: "sample rate",
            });
        }
        Ok(Sound {
            rate: rate.into(),
            channels: vec![samples.to_vec()],
            repeat: None,
        })
    };
    (0..count).map(read_sample).collect()
}

fn read_colours(data: &[u8], offset: usize) -> Option<Vec<Colour>> {
    let words = slice(data, offset, COLOURS * 2)?.as_chunks().0;
    let colours = words.iter().map(|word| u16::from_be_bytes(*word));
    Some(colours.map(hardware_colour).collect())
}

/// The product of `sizes` is the number of bytes in a plane.
fn check_size<const N: usize>(sizes: [usize; N], planes: usize) -> Result<(), MediaError> {
    if !(1..=8).contains(&planes) {
        return Err(MediaError::Unsupported {
            feature: format!("an AMOS picture with {planes} planes"),
        });
    }
    // This could be too large for `usize`.
    let size: u64 = sizes.iter().map(|&size| size as u64).product();
    if size == 0 || size > (MAX_PIXELS / 8) as u64 {
        return Err(MediaError::Invalid {
            context: "picture size",
        });
    }
    Ok(())
}

/// Read the pixels of a bitmap that has one plane after the other.
fn read_planes(bitmap: &[u8], plane_size: usize) -> Vec<u32> {
    let mut values = vec![0; plane_size * 8];
    for (plane, bytes) in bitmap.chunks_exact(plane_size).enumerate() {
        for (pixels, byte) in values.as_chunks_mut::<8>().0.iter_mut().zip(bytes) {
            for (x, value) in pixels.iter_mut().enumerate() {
                *value |= u32::from(byte >> (7 - x) & 1) << plane;
            }
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::picture::Pixels;

    fn words(words: &[u16]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_be_bytes()).collect()
    }

    /// Colour 1 is red, 2 is green and 3 is white.
    fn colours() -> Vec<u8> {
        let mut colours = words(&[0, 0xF00, 0x0F0, 0xFFF]);
        colours.resize(COLOURS * 2, 0);
        colours
    }

    fn bank(kind: &[u8; 8], contents: &[u8]) -> Vec<u8> {
        let mut bank = [
            BANK,
            &words(&[1, 0, 0x8000, contents.len() as u16 + 8]),
            kind,
        ]
        .concat();
        bank.extend(contents);
        bank
    }

    fn pixels(picture: Picture) -> (Vec<Colour>, Vec<u8>) {
        match picture.pixels {
            Pixels::Indexed { palette, data } => (palette, data),
            Pixels::True(_) => panic!("no palette"),
        }
    }

    /// Two images and an empty one between them.
    fn images() -> Vec<u8> {
        [
            b"AmSp",
            &words(&[3])[..],
            &words(&[1, 1, 2, 0, 0, 0xF000, 0xC000]),
            &words(&[0, 0, 0, 0, 0]),
            &words(&[1, 2, 1, 8, 1, 0x0001, 0x8000]),
            &colours(),
        ]
        .concat()
    }

    #[test]
    fn reads_images() {
        let Ok(Some(Bank::Sprites(images))) = read(&images()) else {
            panic!("no images");
        };
        let numbers: Vec<_> = images.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, [1, 3]);
        let (palette, data) = pixels(images[0].1.draw(None));
        assert_eq!(palette, [[0; 3], [255, 0, 0], [0, 255, 0], [255; 3]]);
        assert_eq!(data[..5], [3, 3, 1, 1, 0]);
        let picture = images[1].1.draw(None);
        assert_eq!((picture.width, picture.height), (16, 2));
        assert_eq!(pixels(picture).1[14..18], [0, 1, 1, 0]);

        // Other colours, if there are enough.
        let blue = [[0, 0, 255]; 4];
        assert_eq!(pixels(images[0].1.draw(Some(&blue))).0, blue);
        assert_eq!(pixels(images[0].1.draw(Some(&blue[..2]))).0, palette);
    }

    /// A picture 16 pixels wide, with two bands of eight lines and one plane.
    /// The first column is A, the second B, and the lower band is all C.
    fn packed_picture() -> Vec<u8> {
        let header = words(&[0x0607, 0x1963, 0, 0, 2, 2, 8, 1, 0, 27, 0, 30]);
        // The first byte is the one before the picture starts.
        let bytes = *b"ABC";
        // Flags for the four groups of eight: none, first, first, none.
        let flags = [0x00, 0x80, 0x00];
        [&header[..], &bytes, &flags, &[0b0101_0000]].concat()
    }

    #[test]
    fn unpacks_pictures() {
        let expected: Vec<u8> = [b"AB".repeat(8), b"CC".repeat(8)].concat();
        let check = |file: &[u8]| {
            let Ok(Some(Bank::Picture(image))) = read(file) else {
                panic!("no picture");
            };
            assert_eq!((image.width, image.height), (16, 16));
            assert_eq!(image.values, read_planes(&expected, expected.len()));
            pixels(image.draw(None)).0
        };
        let picture = packed_picture();
        // Shades of grey, as there are no colours.
        assert_eq!(check(&picture), [[0; 3], [255; 3]]);
        assert_eq!(check(&bank(b"Pac.Pic.", &picture)).len(), 2);

        let mut screen = words(&[0x1203, 0x1990]);
        screen.resize(SCREEN_COLOURS, 0);
        screen.extend(colours());
        screen.extend(&picture);
        assert_eq!(check(&screen), [[0; 3], [255, 0, 0]]);

        for length in 4..screen.len() {
            assert!(read(&screen[..length]).is_err(), "{length} bytes");
        }
    }

    #[test]
    fn half_brite_needs_only_32_colours() {
        let image = Image {
            width: 8,
            height: 1,
            planes: 6,
            mode: 0,
            values: vec![33; 8],
            colours: vec![[200; 3]; COLOURS],
        };
        let (palette, _) = pixels(image.draw(None));
        assert_eq!(palette[32..], [[100; 3]; 32]);
        let (palette, _) = pixels(image.draw(Some(&[[80; 3]; 32])));
        assert_eq!(palette[31..33], [[80; 3], [40; 3]]);
        let (palette, _) = pixels(image.draw(Some(&[[80; 3]; 64])));
        assert_eq!(palette, [[80; 3]; 64]);
    }

    #[test]
    fn reads_samples() {
        let sample = |rate: u16, samples: &[u8]| {
            let header = words(&[rate, 0, samples.len() as u16]);
            [b"New Samp", &header[..], samples].concat()
        };
        let first = sample(10000, &[1, 2, 3, 4]);
        let offsets = words(&[2, 0, 10, 0, 10 + first.len() as u16]);
        let contents = [offsets, first, sample(8000, &[5, 6])].concat();
        let Ok(Some(Bank::Sounds(sounds))) = read(&bank(b"Samples ", &contents)) else {
            panic!("no samples");
        };
        assert_eq!(sounds[0].rate, 10000);
        assert_eq!(sounds[0].channels, [[1, 2, 3, 4]]);
        assert_eq!(sounds[1].rate, 8000);
        assert_eq!(sounds[1].channels, [[5, 6]]);
        let truncated = &contents[..contents.len() - 1];
        assert!(read(&bank(b"Samples ", truncated)).is_err());
    }

    #[test]
    fn damaged_banks_do_not_panic() {
        let samples = [&words(&[1, 0, 6])[..], b"New Samp", &words(&[1, 0, 2, 0])].concat();
        for file in [
            images(),
            bank(b"Pac.Pic.", &packed_picture()),
            bank(b"Samples ", &samples),
        ] {
            assert!(read(&file).is_ok());
            for offset in 4..file.len() {
                for value in [0, 1, 0x7F, 0xFF] {
                    let mut damaged = file.clone();
                    damaged[offset] = value;
                    let _ = read(&damaged);
                }
            }
        }
    }

    #[test]
    fn leaves_other_files() {
        for file in [&b"AmBs\0\x01"[..], b"AMOS Basic", b"AmBk", b"FORM", b""] {
            assert!(matches!(read(file), Ok(None)), "{file:?}");
        }
        assert!(matches!(read(&bank(b"Work    ", &[0; 8])), Ok(None)));
    }
}
