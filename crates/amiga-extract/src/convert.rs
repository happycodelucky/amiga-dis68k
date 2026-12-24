//! Chooses how to convert each file on a disk.

use crate::error::MediaError;
use crate::media::{iff, picture, png, raw_screen, rjp, rnc, sound, wav};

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
    /// A WAV file.
    Sound,
    /// A file that was only decompressed, because its contents are not known.
    Unpacked,
}

#[derive(Debug, Clone, Default)]
pub struct Conversion {
    pub outputs: Vec<Output>,
    /// Files that could have been converted, and why they were not.
    pub warnings: Vec<String>,
}

struct Unpacked<'a> {
    path: &'a str,
    data: std::borrow::Cow<'a, [u8]>,
    was_packed: bool,
}

/// Convert pictures to PNG and sounds to WAV, and decompress other files.
///
/// Files that need no conversion are left out. Pass all the files of a disk
/// together, because music can be split between two of them.
pub fn convert_files(sources: &[Source]) -> Conversion {
    let mut conversion = Conversion::default();
    let mut files = Vec::new();
    for source in sources {
        let was_packed = rnc::is_rnc(source.data);
        let data = if was_packed {
            match rnc::unpack(source.data) {
                Ok(data) => data.into(),
                Err(error) => {
                    conversion.warn(source.path, &error);
                    continue;
                }
            }
        } else {
            source.data.into()
        };
        files.push(Unpacked {
            path: source.path,
            data,
            was_packed,
        });
    }

    for file in &files {
        if let Err(error) = conversion.add_file(file) {
            conversion.warn(file.path, &error);
        }
    }
    conversion.add_music(&files);
    conversion
}

impl Conversion {
    fn add_file(&mut self, file: &Unpacked) -> Result<(), MediaError> {
        let picture = match iff::form_type(&file.data) {
            Some(b"ILBM" | b"PBM ") => Some(picture::read(&file.data)?),
            Some(b"8SVX") => {
                let sounds = sound::read(&file.data)?;
                self.add_sounds(file.path, &sounds);
                return Ok(());
            }
            _ if extension(file.path).eq_ignore_ascii_case("raw") => raw_screen::read(&file.data),
            _ => None,
        };
        if let Some(picture) = picture {
            self.outputs.push(Output {
                path: format!("{}.png", stem(file.path)),
                data: png::write(&picture),
                kind: ConversionKind::Picture,
            });
        } else if file.was_packed {
            self.outputs.push(Output {
                path: file.path.to_string(),
                data: file.data.to_vec(),
                kind: ConversionKind::Unpacked,
            });
        }
        Ok(())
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
            match song.and_then(|song| rjp::read(&song.data, &file.data)) {
                Some(sounds) => self.add_sounds(file.path, &sounds),
                None => self
                    .warnings
                    .push(format!("{}: no song describes its samples", file.path)),
            }
        }
    }

    fn warn(&mut self, path: &str, error: &MediaError) {
        self.warnings.push(format!("{path}: {error}"));
    }
}

/// Split a path at the last dot of its last part.
fn split_extension(path: &str) -> (&str, &str) {
    let name = path.rfind('/').map_or(0, |slash| slash + 1);
    match path[name..].rfind('.') {
        Some(dot) if dot > 0 => (&path[..name + dot], &path[name + dot + 1..]),
        _ => (path, ""),
    }
}

fn stem(path: &str) -> &str {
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
        song
    }

    fn converted(sources: &[(&str, &[u8])]) -> (Vec<String>, Vec<String>) {
        let sources: Vec<_> = sources
            .iter()
            .map(|&(path, data)| Source { path, data })
            .collect();
        let conversion = convert_files(&sources);
        let paths = conversion.outputs.into_iter().map(|output| output.path);
        (paths.collect(), conversion.warnings)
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
    fn leaves_other_files_alone() {
        let (paths, warnings) = converted(&[("readme", b"hello"), ("x.raw", &[1; 40])]);
        assert!(paths.is_empty() && warnings.is_empty());
    }
}
