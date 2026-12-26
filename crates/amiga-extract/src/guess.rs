//! Looks for pictures in files whose format is not known, and for the palettes
//! that go with them. It uses nothing that is particular to one program.

use std::collections::BTreeSet;

use crate::bytes::latin1;
use crate::convert::{directory, name, stem, Source, Unpacked};
use crate::media::headerless::{
    find_layout, looks_like_numbers, Fit, Layout, PaletteFormat, MIN_SIZE,
};
use crate::media::picture::Colour;
use crate::media::{amos, iff, long_palette, png, rjp};

/// Files that start like this are not pictures: programs and icons.
const OTHER_FILES: [&[u8]; 2] = [&[0, 0, 3, 0xF3], &[0xE3, 0x10]];

/// The worst rank for a picture that nothing connects to its colours. Without a
/// connection, compressed files can pass for pictures too.
const MAX_LOOSE_RANK: f32 = 0.8;

/// A file that is probably a picture.
#[derive(Debug, Clone)]
pub struct Guess {
    /// The path of the source.
    pub source: String,
    /// The path of the source with the extension `.png`.
    pub path: String,
    /// A PNG file.
    pub data: Vec<u8>,
    /// The layout and where the colours came from, for people to read.
    pub description: String,
}

/// A file with nothing but colours.
struct Palette<'a> {
    path: &'a str,
    planes: usize,
    colours: Vec<Colour>,
}

/// Why a palette belongs to a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    SameName,
    NamedTogether,
    SameNumber,
    BestMatch,
}

impl Link {
    /// The others can be a coincidence.
    fn is_strong(self) -> bool {
        matches!(self, Self::SameName | Self::NamedTogether)
    }

    fn describe(self) -> &'static str {
        match self {
            Self::SameName => "same name",
            Self::NamedTogether => "named together",
            Self::SameNumber => "same number",
            Self::BestMatch => "best match",
        }
    }
}

/// One way to read a file as a picture.
struct Candidate<'a> {
    fit: Fit,
    bitmap: &'a [u8],
    /// The colours, if they are in the same file.
    colours: Option<Vec<Colour>>,
}

/// Find pictures that have no header, and draw them.
///
/// The shape is worked out from the pixels, so it can be wrong, and so can the
/// colours. Pictures in formats that [`convert_files`](crate::convert_files)
/// recognises by their header are left out.
///
/// `others` are the files on the other disks of the same program. They are only
/// searched for palettes.
pub fn guess_pictures(sources: &[Source], others: &[Source]) -> Vec<Guess> {
    let [own, others] = [sources, others].map(|sources| -> Vec<Unpacked> {
        // Damaged files are reported when they are converted.
        let files = sources.iter().map(Unpacked::new);
        files.filter_map(Result::ok).collect()
    });
    let all = || own.iter().chain(&others);
    let palettes: Vec<_> = all().flat_map(read_palettes).collect();
    let mentions: Vec<_> = all().map(|file| names_in(&file.data)).collect();
    let guess = |file| guess_picture(file, &palettes, &mentions);
    own.iter().filter_map(guess).collect()
}

fn guess_picture(
    file: &Unpacked,
    palettes: &[Palette],
    mentions: &[BTreeSet<String>],
) -> Option<Guess> {
    let data = &file.data[..];
    let is_known = iff::form_type(data).is_some()
        || amos::is_amos(data)
        || rjp::is_song(data)
        || rjp::is_instruments(data)
        || OTHER_FILES.iter().any(|start| data.starts_with(start));
    if is_known || data.len() < MIN_SIZE {
        return None;
    }

    // The colours can be in the file, or in another. Tables of numbers can look
    // like colours too, so for those only the size of a screen will do.
    let is_table = looks_like_numbers(data);
    let mut candidates = Vec::new();
    for format in PaletteFormat::ALL {
        let ends = [
            data.split_at_checked(format.size()),
            (data.len().checked_sub(format.size()))
                .map(|size| data.split_at(size))
                .map(|(bitmap, palette)| (palette, bitmap)),
        ];
        for (palette, bitmap) in ends.into_iter().flatten() {
            let Some(colours) = format.read(palette) else {
                continue;
            };
            let fit = find_layout(bitmap, format.planes)
                .filter(|fit| !is_table || fit.layout.is_screen());
            candidates.extend(fit.map(|fit| Candidate {
                fit,
                bitmap,
                colours: Some(colours),
            }));
        }
    }
    if !is_table {
        let planes: BTreeSet<_> = palettes.iter().map(|palette| palette.planes).collect();
        let fits = planes
            .into_iter()
            .filter_map(|planes| find_layout(data, planes));
        candidates.extend(fits.map(|fit| Candidate {
            fit,
            bitmap: data,
            colours: None,
        }));
    }
    // If nothing connects the best one to its colours, another can be right.
    candidates.sort_by(|a, b| a.fit.rank.total_cmp(&b.fit.rank));
    (candidates.into_iter()).find_map(|candidate| draw(file, candidate, palettes, mentions))
}

fn draw(
    file: &Unpacked,
    candidate: Candidate,
    palettes: &[Palette],
    mentions: &[BTreeSet<String>],
) -> Option<Guess> {
    let Candidate {
        fit,
        bitmap,
        colours,
    } = candidate;
    let layout = fit.layout;
    let (colours, origin) = match colours {
        Some(colours) => (colours, "in the file".to_string()),
        None => {
            let (palette, link) = choose_palette(file.path, &layout, bitmap, palettes, mentions)?;
            if !link.is_strong() && fit.rank > MAX_LOOSE_RANK {
                return None;
            }
            (
                palette.colours.clone(),
                format!("from {} ({})", palette.path, link.describe()),
            )
        }
    };
    Some(Guess {
        source: file.path.to_string(),
        path: format!("{}.png", stem(file.path)),
        data: png::write(&layout.draw(bitmap, colours)),
        description: format!("{layout}, colours {origin}"),
    })
}

fn read_palettes<'a>(file: &'a Unpacked) -> Vec<Palette<'a>> {
    let palette = |colours: Vec<Colour>| Palette {
        path: file.path,
        planes: colours.len().ilog2() as usize,
        colours,
    };
    let formats = PaletteFormat::ALL.iter();
    let palettes = formats.filter_map(|format| format.read(&file.data));
    (palettes.chain(long_palette::read(&file.data)))
        .map(palette)
        .collect()
}

/// Find the palette for a picture, and say why it is the one.
fn choose_palette<'a, 'b>(
    path: &str,
    layout: &Layout,
    bitmap: &[u8],
    palettes: &'a [Palette<'b>],
    mentions: &[BTreeSet<String>],
) -> Option<(&'a Palette<'b>, Link)> {
    let picture = base_name(path);
    // Those of the same disk are first, and stay so.
    let mut palettes: Vec<_> = (palettes.iter())
        .filter(|palette| palette.planes == layout.planes())
        .map(|palette| (palette, base_name(palette.path)))
        .collect();
    palettes.sort_by_key(|(palette, _)| directory(palette.path) != directory(path));

    if let Some((palette, _)) = palettes.iter().find(|(_, name)| *name == picture) {
        return Some((palette, Link::SameName));
    }

    // A file that names the picture and only a few others says a lot.
    let file_name = name(path).to_lowercase();
    let votes = |palette: &str| -> f32 {
        (mentions.iter())
            .filter(|names| names.contains(&file_name))
            .map(|names| {
                let is_named = |palette: &str| names.iter().any(|name| stem(name) == palette);
                let named: BTreeSet<_> = (palettes.iter())
                    .map(|(_, name)| name)
                    .filter(|name| is_named(name))
                    .collect();
                if is_named(palette) {
                    1.0 / named.len() as f32
                } else {
                    0.0
                }
            })
            .sum()
    };
    let mut most = 0.0;
    let mut named = None;
    for (palette, name) in &palettes {
        let votes = votes(name);
        if votes > most {
            (most, named) = (votes, Some(*palette));
        }
    }
    if let Some(palette) = named {
        return Some((palette, Link::NamedTogether));
    }

    let steps = |palette: &Palette| layout.colour_steps(bitmap, &palette.colours);
    let mut palettes: Vec<_> = (palettes.iter())
        .map(|(palette, name)| (steps(palette), *palette, name))
        .collect();
    palettes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let best = palettes.first()?.1;
    // The same number can be a coincidence, and then the colours do not suit.
    if palettes.len() > 2 {
        palettes.pop();
    }
    let number = last_number(&picture);
    let same_number =
        (palettes.iter()).find(|(_, _, name)| number.is_some() && last_number(name) == number);
    Some(match same_number {
        Some((_, palette, _)) => (palette, Link::SameNumber),
        None => (best, Link::BestMatch),
    })
}

/// The names of files that a file mentions, in lower case. Only those with an
/// extension stand out from other text.
fn names_in(data: &[u8]) -> BTreeSet<String> {
    let is_name = |byte: &u8| byte.is_ascii_alphanumeric() || b"._-".contains(byte);
    data.split(|byte| !is_name(byte))
        .filter(|word| word.len() <= 32 && stem(&latin1(word)).len() < word.len())
        .map(|word| latin1(word).to_ascii_lowercase())
        .collect()
}

/// The last part of a path, in lower case and without its extension.
fn base_name(path: &str) -> String {
    stem(name(path)).to_lowercase()
}

/// The number at the end of a name.
fn last_number(name: &str) -> Option<&str> {
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let number = name[start..].trim_start_matches('0');
    (start < name.len()).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 320;
    const HEIGHT: usize = 64;

    /// A picture of bars and circles in 16 colours, line by line.
    fn picture() -> Vec<u8> {
        let mut data = vec![0; WIDTH / 8 * HEIGHT * 4];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let distance = (x % 64).abs_diff(32).pow(2) + y.abs_diff(32).pow(2);
                let pixel = if distance < 700 {
                    distance / 90
                } else {
                    8 + x / 40
                };
                for plane in (0..4).filter(|plane| pixel >> plane & 1 == 1) {
                    data[(y * 4 + plane) * WIDTH / 8 + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        data
    }

    /// Colours that go from black to this one, in steps.
    fn ramp(brightest: u16) -> Vec<u8> {
        (0..16)
            .flat_map(|n| (brightest * n).to_be_bytes())
            .collect()
    }

    /// Colours that jump between dark and light.
    fn jumps() -> Vec<u8> {
        let colour = |n: u16| if n.is_multiple_of(2) { n } else { 0xFF0 + n };
        (0..16).flat_map(|n| colour(n).to_be_bytes()).collect()
    }

    fn guess(files: &[(&str, &[u8])], others: &[(&str, &[u8])]) -> Vec<String> {
        let [files, others] = [files, others].map(|files| -> Vec<Source> {
            let files = files.iter();
            files.map(|&(path, data)| Source { path, data }).collect()
        });
        let guesses = guess_pictures(&files, &others).into_iter();
        guesses
            .map(|guess| format!("{}: {}", guess.path, guess.description))
            .collect()
    }

    const SHAPE: &str = "320x64, 4 planes line by line, colours";

    #[test]
    fn finds_colours_in_the_file() {
        let expected = [format!("a/x.png: {SHAPE} in the file")];
        let [front, end] = [[ramp(1), picture()], [picture(), ramp(1)]].map(|p| p.concat());
        assert_eq!(guess(&[("a/x.bin", &front)], &[]), expected);
        assert_eq!(guess(&[("a/x.bin", &end)], &[]), expected);
    }

    #[test]
    fn finds_colours_in_other_files() {
        let picture = picture();
        let [red, green, jumps] = [ramp(0x100), ramp(0x10), jumps()];
        let list = b"\0\x05Hills.pal\0X3.GFX\0".as_slice();
        let file = ("x3.gfx", picture.as_slice());
        let palettes = [
            ("a3.pal", red.as_slice()),
            ("b.pal", &green),
            ("hills.pal", &jumps),
        ];
        let from = |origin| [format!("x3.png: {SHAPE} from {origin}")];

        // The number, unless the colours do not suit.
        assert_eq!(guess(&[file], &palettes), from("a3.pal (same number)"));
        let unsuitable = [palettes[0], palettes[1], ("c/a3.pal", &jumps)];
        assert_eq!(
            guess(&[file], &unsuitable[1..]),
            from("c/a3.pal (same number)")
        );
        let unsuitable = [("a.pal", red.as_slice()), palettes[1], ("a3.pal", &jumps)];
        assert_eq!(guess(&[file], &unsuitable), from("a.pal (best match)"));
        // A file that mentions both says more, and the same name even more.
        let with_list = [&palettes[..], &[("list", list)]].concat();
        assert_eq!(
            guess(&[file], &with_list),
            from("hills.pal (named together)")
        );
        let with_name = [&with_list[..], &[("d/X3.pal", &green)]].concat();
        assert_eq!(guess(&[file], &with_name), from("d/X3.pal (same name)"));
        // The nearest one comes first.
        let own = [file, ("x3.pal", red.as_slice())];
        assert_eq!(guess(&own, &with_name), from("x3.pal (same name)"));
    }

    #[test]
    fn needs_a_reason_for_a_poor_picture() {
        // Replace some of the bytes with noise.
        let mut picture = picture();
        let mut noise = 1u32;
        for byte in &mut picture {
            noise = noise.wrapping_mul(0x41C6_4E6D).wrapping_add(12345);
            if noise >> 16 & 0xFF < 90 {
                *byte = (noise >> 24) as u8;
            }
        }
        let colours = ramp(1);
        let count = |palette| guess(&[("x.gfx", &picture), (palette, &colours)], &[]).len();
        assert_eq!(count("x.pal"), 1);
        assert_eq!(count("y.pal"), 0);

        // A palette for five planes must not hide the one with the right name.
        let five: Vec<u8> = (0..32u16).flat_map(|n| n.to_be_bytes()).collect();
        let files = [
            ("x.gfx", picture.as_slice()),
            ("x.pal", &colours),
            ("y.pal", &five),
        ];
        assert_eq!(guess(&files, &[]).len(), 1);
    }

    #[test]
    fn leaves_other_files_alone() {
        let palette = ramp(1);
        let program = [&[0, 0, 3, 0xF3], &picture()[4..]].concat();
        let numbers: Vec<u8> = (0..5000u16).flat_map(|n| (n % 90).to_be_bytes()).collect();
        let files = [
            ("a.pal", palette.as_slice()),
            ("program", &program),
            ("numbers", &numbers),
            ("empty", &[]),
            ("damaged", b"RNC\x01"),
        ];
        assert!(guess(&files, &[]).is_empty());
        // Nothing says how many colours this has.
        assert!(guess(&[("x", &picture())], &[]).is_empty());
    }

    #[test]
    fn finds_names() {
        let names = names_in(b"\0df0:gfx/Tiles.BLK\0no-dot\xFF.\0a.b");
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        assert_eq!(names, ["a.b", "tiles.blk"]);
        assert_eq!(last_number("block010"), Some("10"));
        assert_eq!(last_number("block"), None);
    }
}
