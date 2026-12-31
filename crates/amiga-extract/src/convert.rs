//! Chooses how to convert each file on a disk.

use crate::error::MediaError;
use crate::media::{
    amos, cycling, iff, long_palette, marvin, picture, png, powerpacker, raw_screen, rjp, rnc,
    sound, tiles, wav,
};

/// A file to convert.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub path: &'a str,
    pub data: &'a [u8],
}

/// A converted file.
#[derive(Debug, Clone)]
pub struct Output {
    /// The path of the source with another extension, or a name in a directory
    /// called after the source.
    pub path: String,
    pub data: Vec<u8>,
    pub kind: ConversionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionKind {
    /// A PNG file.
    Picture,
    /// An animated PNG file of a picture that cycles colours. It is called
    /// after the picture, with `-cycle` at the end.
    Animation,
    /// A WAV file of one sound.
    Sound,
    /// A WAV file of a piece of music.
    Music,
    /// A file that was only decompressed, because its contents are not known.
    Unpacked,
}

#[derive(Debug, Clone, Default)]
pub struct Conversion {
    pub outputs: Vec<Output>,
    /// Files that could have been converted, and why they were not.
    pub warnings: Vec<String>,
}

/// A file, decompressed if it was compressed.
pub(crate) struct Unpacked<'a> {
    pub path: &'a str,
    pub data: std::borrow::Cow<'a, [u8]>,
    was_packed: bool,
}

impl<'a> Unpacked<'a> {
    pub fn new(source: &Source<'a>) -> Result<Self, MediaError> {
        let unpacked = if rnc::is_rnc(source.data) {
            Some(rnc::unpack(source.data)?)
        } else if powerpacker::is_powerpacker(source.data) {
            Some(powerpacker::unpack(source.data)?)
        } else {
            None
        };
        Ok(Self {
            path: source.path,
            was_packed: unpacked.is_some(),
            data: unpacked.map_or(source.data.into(), Into::into),
        })
    }
}

/// Convert pictures to PNG and sounds to WAV, and decompress other files.
///
/// Files that need no conversion are left out. Pass all the files of a disk
/// together, because some need others: music its instruments, and map tiles
/// their palette.
///
/// `others` are the files on the other disks of the same program, if there are
/// any. They are not converted, but a picture can use a palette from there if
/// its own disk does not have one.
pub fn convert_files(sources: &[Source], others: &[Source]) -> Conversion {
    let mut conversion = Conversion::default();
    let mut files = Vec::new();
    for source in sources {
        match Unpacked::new(source) {
            Ok(file) => files.push(file),
            Err(error) => conversion.warn(source.path, &error),
        }
    }
    // Damaged files are left to the conversion of their own disk.
    let others: Vec<_> = others
        .iter()
        .filter(|source| {
            ["pal", "map"]
                .iter()
                .any(|wanted| extension(source.path).eq_ignore_ascii_case(wanted))
        })
        .filter_map(|source| Unpacked::new(source).ok())
        .collect();

    // Where to look for a palette: this disk, and then all of them.
    let places = [
        files.iter().collect(),
        files.iter().chain(&others).collect::<Vec<_>>(),
    ];
    for file in &files {
        if let Err(error) = conversion.add_file(file, &places) {
            conversion.warn(file.path, &error);
        }
    }
    conversion.add_music(&files);
    conversion
}

impl Conversion {
    fn add_file(&mut self, file: &Unpacked, places: &[Vec<&Unpacked>]) -> Result<(), MediaError> {
        let picture = match iff::form_type(&file.data) {
            Some(b"ILBM" | b"PBM ") => Some(picture::read(&file.data)?),
            Some(b"8SVX") => {
                let sounds = sound::read(&file.data)?;
                self.add_sounds(file.path, &sounds);
                return Ok(());
            }
            _ if amos::is_amos(&file.data) => {
                let bank = amos::read(&file.data)?;
                if let Some(bank) = bank {
                    self.add_bank(file, &bank, places);
                    return Ok(());
                }
                None
            }
            _ if has_extension(file, "raw") => raw_screen::read(&file.data),
            _ if has_extension(file, "blk") && tiles::is_tiles(&file.data) => {
                let picture = places
                    .iter()
                    .find_map(|files| find_palette(file, files))
                    .and_then(|palette| tiles::read(&file.data, palette));
                if picture.is_none() {
                    self.warnings
                        .push(format!("{}: no palette for these tiles", file.path));
                }
                picture
            }
            _ if has_extension(file, "fbb64") && marvin::is_sheet(&file.data) => {
                let sheet = stem(name(file.path));
                let palette = marvin::palette_name(sheet);
                let picture = places
                    .iter()
                    .find_map(|files| {
                        let palette = sibling(file, &palette, "pal", files)?;
                        marvin::read_palette_for(sheet, &palette.data)
                    })
                    .and_then(|palette| marvin::read_sheet(&file.data, palette));
                if picture.is_none() {
                    self.warnings
                        .push(format!("{}: no palette for this picture", file.path));
                }
                picture
            }
            _ if has_extension(file, "dat") => marvin::read_scene(&file.data),
            _ => None,
        };
        if let Some(picture) = picture {
            self.outputs.push(Output {
                path: format!("{}.png", stem(file.path)),
                data: png::write(&picture),
                kind: ConversionKind::Picture,
            });
            if let Some(data) = animation(&file.data, &picture) {
                self.outputs.push(Output {
                    path: format!("{}-cycle.png", stem(file.path)),
                    data,
                    kind: ConversionKind::Animation,
                });
            }
        } else if file.was_packed {
            self.outputs.push(Output {
                path: file.path.to_string(),
                data: file.data.to_vec(),
                kind: ConversionKind::Unpacked,
            });
        }
        Ok(())
    }

    /// The images of a bank go in a directory, with their numbers as names.
    fn add_bank(&mut self, file: &Unpacked, bank: &amos::Bank, places: &[Vec<&Unpacked>]) {
        let colours = || {
            places
                .iter()
                .find_map(|files| find_long_palette(file, files))
        };
        let mut add = |path, data| {
            self.outputs.push(Output {
                path,
                data,
                kind: ConversionKind::Picture,
            });
        };
        let (images, write): (_, fn(&picture::Picture) -> Vec<u8>) = match bank {
            amos::Bank::Sounds(sounds) => return self.add_sounds(file.path, sounds),
            amos::Bank::Picture(image) => {
                let picture = image.draw(colours().as_deref());
                return add(format!("{}.png", stem(file.path)), png::write(&picture));
            }
            amos::Bank::Sprites(images) => (images, png::write_sprite),
            amos::Bank::Icons(images) => (images, png::write),
        };
        let colours = colours();
        for (number, image) in images {
            let path = format!("{}/{number:03}.png", stem(file.path));
            add(path, write(&image.draw(colours.as_deref())));
        }
    }

    /// One sound goes next to its source. Several go in a directory.
    fn add_sounds(&mut self, source: &str, sounds: &[wav::Sound]) {
        for (index, sound) in sounds.iter().enumerate() {
            let path = match sounds.len() {
                1 => format!("{}.wav", stem(source)),
                _ => format!("{}/{:02}.wav", stem(source), index + 1),
            };
            self.outputs.push(Output {
                path,
                data: wav::write(sound),
                kind: ConversionKind::Sound,
            });
        }
    }

    /// Find the instruments of each song. They have the same name, unless only
    /// one song and one set of instruments are left.
    fn add_music(&mut self, files: &[Unpacked]) {
        let same_name =
            |a: &Unpacked, b: &Unpacked| stem(a.path).eq_ignore_ascii_case(stem(b.path));
        let (songs, other): (Vec<_>, Vec<_>) =
            files.iter().partition(|file| rjp::is_song(&file.data));
        let instruments: Vec<_> = other
            .into_iter()
            .filter(|file| rjp::is_instruments(&file.data))
            .collect();
        let alone = |file: &&&Unpacked, others: &[&Unpacked]| {
            !others.iter().any(|other| same_name(file, other))
        };
        let single_songs: Vec<_> = songs.iter().filter(|s| alone(s, &instruments)).collect();
        let single_instruments: Vec<_> = instruments.iter().filter(|i| alone(i, &songs)).collect();

        for file in &instruments {
            let song = songs.iter().find(|song| same_name(song, file)).or(
                match (&single_songs[..], &single_instruments[..]) {
                    ([song], [only]) if std::ptr::eq(**only, *file) => Some(*song),
                    _ => None,
                },
            );
            let music = song.and_then(|song| Some((song, rjp::read(&song.data, &file.data)?)));
            let Some((song, music)) = music else {
                self.warnings
                    .push(format!("{}: no song describes its samples", file.path));
                continue;
            };
            self.add_sounds(file.path, &music.samples);
            for (number, recording) in &music.songs {
                self.outputs.push(Output {
                    path: format!("{}/song{number:02}.wav", stem(song.path)),
                    data: wav::write_recording(recording),
                    kind: ConversionKind::Music,
                });
            }
        }
    }

    fn warn(&mut self, path: &str, error: &MediaError) {
        self.warnings.push(format!("{path}: {error}"));
    }
}

/// Animate an IFF picture that cycles colours.
fn animation(file: &[u8], picture: &picture::Picture) -> Option<Vec<u8>> {
    iff::form_type(file)?;
    let frames = cycling::animate(picture, &cycling::read_ranges(file))?;
    png::write_animation(picture, &frames)
}

fn has_extension(file: &Unpacked, wanted: &str) -> bool {
    extension(file.path).eq_ignore_ascii_case(wanted)
}

/// Find the colours of some map tiles: a palette with the same name, or that
/// of the main tiles of a map which uses both.
fn find_palette(blocks: &Unpacked, files: &[&Unpacked]) -> Option<Vec<[u8; 3]>> {
    let palette = |tiles: &str| {
        sibling(blocks, stem(tiles), "pal", files).and_then(|file| tiles::read_palette(&file.data))
    };
    palette(name(blocks.path)).or_else(|| {
        files
            .iter()
            .filter(|file| has_extension(file, "map"))
            .filter_map(|file| tiles::map_tiles(&file.data))
            .filter(|names| names[1].eq_ignore_ascii_case(name(blocks.path)))
            .find_map(|names| palette(&names[0]))
    })
}

/// Find the colours of a picture in a file of their own. It has the name of the
/// picture, with or without its extension. Numbers after the name are for
/// several sets of colours, and then this is the first.
fn find_long_palette(picture: &Unpacked, files: &[&Unpacked]) -> Option<Vec<[u8; 3]>> {
    let lower = |name: &str| name.to_ascii_lowercase();
    let full_name = lower(name(picture.path));
    let short_name = stem(&full_name);
    let palettes = files.iter().filter(|file| {
        has_extension(file, "pal")
            && directory(file.path).eq_ignore_ascii_case(directory(picture.path))
    });
    let mut named: Vec<_> = palettes
        .map(|file| (lower(stem(name(file.path))), file))
        .filter(|(palette, _)| {
            let number = palette.strip_prefix(short_name);
            *palette == full_name
                || number.is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
        })
        // Another picture can have that name with the number.
        .filter(|(palette, _)| {
            *palette == full_name
                || palette == short_name
                || !files.iter().any(|file| {
                    let other = lower(name(file.path));
                    !has_extension(file, "pal") && stem(&other) == palette
                })
        })
        .collect();
    named.sort_by(|(a, _), (b, _)| (a != &full_name, a).cmp(&(b != &full_name, b)));
    (named.iter()).find_map(|(_, file)| long_palette::read(&file.data))
}

/// Find a file in the same directory as another, on any disk. The name is without an
/// extension.
fn sibling<'a, 'b>(
    file: &Unpacked,
    wanted: &str,
    extension: &str,
    files: &[&'a Unpacked<'b>],
) -> Option<&'a Unpacked<'b>> {
    files.iter().copied().find(|other| {
        has_extension(other, extension)
            && directory(other.path) == directory(file.path)
            && stem(name(other.path)).eq_ignore_ascii_case(wanted)
    })
}

pub(crate) fn directory(path: &str) -> &str {
    &path[..path.len() - name(path).len()]
}

/// The last part of a path.
pub(crate) fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Split a path at the last dot of its last part.
fn split_extension(path: &str) -> (&str, &str) {
    let name = path.len() - name(path).len();
    match path[name..].rfind('.') {
        Some(dot) if dot > 0 => (&path[..name + dot], &path[name + dot + 1..]),
        _ => (path, ""),
    }
}

pub(crate) fn stem(path: &str) -> &str {
    split_extension(path).0
}

fn extension(path: &str) -> &str {
    split_extension(path).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_only_the_last_name() {
        assert_eq!(split_extension("a.b/c"), ("a.b/c", ""));
        assert_eq!(split_extension("a.b/c.d.e"), ("a.b/c.d", "e"));
        assert_eq!(split_extension("a/.info"), ("a/.info", ""));
    }

    fn song(length: u16) -> Vec<u8> {
        let mut song = b"RJP1SMOD\0\0\0\x20".to_vec();
        song.resize(song.len() + 18, 0);
        song.extend(length.to_be_bytes());
        song.resize(44, 0);
        song.extend([0; 6 * 4]);
        song
    }

    fn sources<'a>(files: &[(&'a str, &'a [u8])]) -> Vec<Source<'a>> {
        let files = files.iter();
        files.map(|&(path, data)| Source { path, data }).collect()
    }

    fn converted(files: &[(&str, &[u8])]) -> (Vec<String>, Vec<String>) {
        let conversion = convert_files(&sources(files), &[]);
        let paths = conversion.outputs.into_iter().map(|output| output.path);
        (paths.collect(), conversion.warnings)
    }

    #[test]
    fn only_sprites_are_transparent() {
        let image = [0, 1, 0, 1, 0, 1, 0, 0, 0, 0, 0x80, 0];
        let is_transparent = |kind: &[u8]| {
            let bank = [kind, b"\0\x01", &image, &[0; 64]].concat();
            let outputs = convert_files(&sources(&[("x", &bank)]), &[]).outputs;
            outputs[0].data.windows(4).any(|name| name == b"tRNS")
        };
        assert!(is_transparent(b"AmSp"));
        assert!(!is_transparent(b"AmIc"));
    }

    /// The bank has two sprites of one plane.
    #[test]
    fn finds_the_colours_of_amos_images() {
        let sprite = [0, 1, 0, 1, 0, 1, 0, 0, 0, 0, 0x80, 0];
        let bank = [b"AmSp\0\x02", &sprite[..], &sprite, &[0; 64]].concat();
        let palette = |level: u8| {
            let colours = (0..16).flat_map(|n| [level * (n % 2), 0, 0, 0].repeat(3));
            colours.collect::<Vec<u8>>()
        };
        let [first, second] = [palette(1), palette(2)];
        let convert = |palettes: &[&str], others: &[(&str, &[u8])]| {
            let mut files = vec![("a/Jet.abk", bank.as_slice())];
            files.extend(palettes.iter().map(|&path| (path, second.as_slice())));
            files.push(("b/jet.pal", &first));
            let outputs = convert_files(&sources(&files), &sources(others)).outputs;
            let paths: Vec<_> = outputs.iter().map(|output| output.path.as_str()).collect();
            assert_eq!(paths, ["a/Jet/001.png", "a/Jet/002.png"]);
            outputs[0].data.clone()
        };
        let plain = convert(&[], &[]);
        let coloured = convert(&["a/JET.abk.pal"], &[]);
        assert_ne!(plain, coloured);
        assert_eq!(convert(&["a/jet.pal"], &[]), coloured);
        assert_eq!(convert(&["a/jet01.pal"], &[]), coloured);
        // The full name is the best, and this disk goes before the others.
        let other = [("a/jet.abk.pal", first.as_slice())];
        assert_eq!(convert(&["a/jet.pal"], &other), coloured);
        assert_ne!(convert(&[], &other), plain);
        // These are for something else.
        assert_eq!(convert(&["a/jets.pal"], &[]), plain);
        assert_eq!(convert(&["a/jet2.pal"], &[]), coloured);
        let with_picture = [("a/Jet.abk", bank.as_slice()), ("a/jet2.pal", &second)];
        let with_picture = [&with_picture[..], &[("a/jet2.iff", b"")]].concat();
        let outputs = convert_files(&sources(&with_picture), &[]).outputs;
        assert_eq!(outputs[0].data, plain);
    }

    #[test]
    fn pairs_songs_with_instruments() {
        let song = song(3);
        let instruments = b"RJP1abcdef".as_slice();
        // By name, and then the two that are left.
        let (paths, warnings) = converted(&[
            ("a.SNG", &song),
            ("x4.sng", &song),
            ("a.ins", instruments),
            ("x1.ins", instruments),
        ]);
        assert_eq!(paths, ["a.wav", "x1.wav"]);
        assert!(warnings.is_empty(), "{warnings:?}");
        // Either song could be the right one.
        let (paths, warnings) =
            converted(&[("a.sng", &song), ("b.sng", &song), ("c.ins", instruments)]);
        assert!(paths.is_empty());
        assert_eq!(warnings, ["c.ins: no song describes its samples"]);
    }

    #[test]
    fn finds_the_palette_of_tiles() {
        let mut map = b"base.blk".to_vec();
        map.resize(16, 0);
        map.extend(b"sub.blk");
        map.resize(80, 0);
        map.extend(b"cfed");
        let tiles = [0; 128].as_slice();
        let (paths, warnings) = converted(&[
            ("d/BASE.BLK", tiles),
            ("d/SUB.BLK", tiles),
            ("d/other.blk", tiles),
            ("d/one.map", &map),
            ("d/base.pal", &[0; 32]),
            ("other.pal", &[0; 32]),
        ]);
        assert_eq!(paths, ["d/BASE.png", "d/SUB.png"]);
        assert_eq!(warnings, ["d/other.blk: no palette for these tiles"]);
    }

    /// A palette of Marvin's Marvellous Adventure with this first colour.
    fn sheet_palette(first: [u8; 4]) -> Vec<u8> {
        let mut palette = vec![0; 256];
        palette[..4].copy_from_slice(&first);
        // The colours that objects need.
        palette[12..24].copy_from_slice(&[3, 0x50, 1, 0, 6, 0x80, 2, 0xF0, 8, 0xD0, 0xF, 0xF0]);
        palette
    }

    #[test]
    fn finds_the_palette_of_a_sheet() {
        let sheet = vec![0; 96_000];
        let palette = sheet_palette([0; 4]);
        let (paths, warnings) = converted(&[
            ("d/block01.fbb64", &sheet),
            ("d/objects01.fbb64", &sheet),
            ("d/objects02.fbb64", &sheet),
            ("d/objects03.fbb64", &sheet),
            ("d/block01.pal", &palette),
            ("block02.pal", &palette),
            ("d/block03.pal", &[0; 256]),
        ]);
        assert_eq!(paths, ["d/block01.png", "d/objects01.png"]);
        assert_eq!(
            warnings,
            [
                "d/objects02.fbb64: no palette for this picture",
                "d/objects03.fbb64: no palette for this picture",
            ]
        );
    }

    /// The colours of the first picture.
    fn palette(conversion: &Conversion) -> &[u8] {
        let png = &conversion.outputs[0].data;
        let start = png.windows(4).position(|name| name == b"PLTE").unwrap();
        &png[start + 4..]
    }

    #[test]
    fn finds_palettes_on_other_disks() {
        let sheet = vec![0; 96_000];
        let red = sheet_palette([0x0F, 0, 0x0F, 0]);
        let blue = sheet_palette([0, 0x0F, 0, 0x0F]);
        let own = [("d/objects01.fbb64", sheet.as_slice())];
        let others = [
            ("block01.pal", red.as_slice()),
            ("d/block01.pal", &blue),
            // Only palettes are used.
            ("d/block01.fbb64", &sheet),
        ];
        let conversion = convert_files(&sources(&own), &sources(&others));
        assert_eq!(conversion.outputs.len(), 1);
        assert!(conversion.warnings.is_empty());
        assert!(palette(&conversion).starts_with(&[0, 0, 0xFF]));

        // The disk's own palette comes first.
        let own = [own[0], ("d/block01.pal", &red)];
        let conversion = convert_files(&sources(&own), &sources(&others));
        assert!(palette(&conversion).starts_with(&[0xFF, 0, 0]));
    }

    #[test]
    fn finds_maps_on_other_disks() {
        let mut map = b"base.blk".to_vec();
        map.resize(16, 0);
        map.extend(b"sub.blk");
        map.resize(80, 0);
        map.extend(b"cfed");
        let conversion = convert_files(
            &sources(&[("SUB.BLK", &[0; 128])]),
            &sources(&[("one.map", &map), ("base.pal", &[0; 32])]),
        );
        assert_eq!(conversion.outputs[0].path, "SUB.png");
    }

    #[test]
    fn unpacks_powerpacker() {
        // One literal.
        let packed = b"PP20\x09\x0A\x0C\x0D\0\0\x04\x10\0\0\x01\0";
        let (paths, warnings) = converted(&[("a", packed), ("b", &packed[..12])]);
        assert_eq!(paths, ["a"]);
        assert_eq!(warnings, ["b: invalid compressed data"]);
    }

    #[test]
    fn leaves_other_files_alone() {
        let (paths, warnings) = converted(&[("readme", b"hello"), ("x.raw", &[1; 40])]);
        assert!(paths.is_empty() && warnings.is_empty());
    }
}
