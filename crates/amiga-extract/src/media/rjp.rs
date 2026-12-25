//! Music by Richard Joseph's player, which keeps a song and its instruments
//! in separate files.
//!
//! `docs/research/richard-joseph-music.md` describes the format.

mod player;

use std::collections::BTreeSet;

use super::wav::{Recording, Sound};
use crate::bytes::{slice, u16_at, u32_at};

const SONG_MAGIC: &[u8] = b"RJP1SMOD";
const INSTRUMENTS_MAGIC: &[u8] = b"RJP1";
const INSTRUMENT: usize = 32;

/// The player changes the rate for each note, so there is no single right one.
/// This is the usual choice, note C-2 on a PAL Amiga.
const RATE: u32 = 8287;

/// A song file.
pub struct Song<'a> {
    /// 32 bytes for each instrument.
    instruments: &'a [u8],
    /// 6 bytes for each way that a volume can change during a note.
    envelopes: &'a [u8],
    /// The sequences of the four voices, for each song.
    songs: &'a [u8],
    /// Where each sequence and pattern starts.
    sequence_offsets: &'a [u8],
    pattern_offsets: &'a [u8],
    /// Lists of patterns.
    sequences: &'a [u8],
    /// Notes and commands.
    patterns: &'a [u8],
}

impl<'a> Song<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let mut offset = SONG_MAGIC.len();
        let mut part = || {
            let size = u32_at(data, offset)? as usize;
            let part = slice(data, offset + 4, size)?;
            offset += 4 + size;
            Some(part)
        };
        Some(Song {
            instruments: part()?,
            envelopes: part()?,
            songs: part()?,
            sequence_offsets: part()?,
            pattern_offsets: part()?,
            sequences: part()?,
            patterns: part()?,
        })
    }
}

/// What a song and its instruments contain.
pub struct Music {
    /// The number of each song, and what it sounds like.
    pub songs: Vec<(usize, Recording)>,
    /// The different sounds that they use, in the order of the samples.
    pub samples: Vec<Sound>,
}

pub fn is_song(data: &[u8]) -> bool {
    data.starts_with(SONG_MAGIC)
}

pub fn is_instruments(data: &[u8]) -> bool {
    data.starts_with(INSTRUMENTS_MAGIC) && !is_song(data)
}

/// Read a song file and its instruments.
///
/// Returns `None` if a sound is outside the file, which means that these
/// instruments belong to another song.
pub fn read(song: &[u8], instruments: &[u8]) -> Option<Music> {
    let song = Song::new(song)?;
    let memory = instruments.get(INSTRUMENTS_MAGIC.len()..)?;
    Some(Music {
        samples: read_samples(&song, memory)?,
        songs: player::render_all(&song, memory),
    })
}

fn read_samples(song: &Song, samples: &[u8]) -> Option<Vec<Sound>> {
    // Several instruments can share samples, at different volumes.
    let mut parts = BTreeSet::new();
    for instrument in song.instruments.as_chunks::<INSTRUMENT>().0 {
        let base = u32_at(instrument, 0)? as usize;
        // The player counts in words.
        let bytes = |offset| u16_at(instrument, offset).map_or(0, |words| usize::from(words) * 2);
        let (start, length, repeat, repeat_length) = (bytes(16), bytes(18), bytes(20), bytes(22));
        // One word means silence, or that nothing repeats.
        if length > 2 {
            let repeat = (repeat_length > 2 && repeat >= start)
                .then(|| (repeat - start, repeat - start + repeat_length));
            parts.insert((base + start, length, repeat));
        }
    }
    parts
        .into_iter()
        .map(|(start, length, repeat)| {
            Some(Sound {
                rate: RATE,
                channels: vec![slice(samples, start, length)?.to_vec()],
                repeat,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instrument(base: u32, start: u16, length: u16, repeat: (u16, u16)) -> Vec<u8> {
        let mut entry = base.to_be_bytes().to_vec();
        entry.resize(16, 0);
        for value in [start, length, repeat.0, repeat.1] {
            entry.extend(value.to_be_bytes());
        }
        entry.resize(INSTRUMENT, 0);
        entry
    }

    #[test]
    fn finds_each_sound_once() {
        let table = [
            instrument(0, 0, 1, (0, 1)),
            instrument(2, 1, 2, (2, 1)),
            instrument(2, 0, 3, (1, 2)),
            instrument(2, 1, 2, (2, 1)),
        ]
        .concat();
        let mut song = SONG_MAGIC.to_vec();
        song.extend((table.len() as u32).to_be_bytes());
        song.extend(table);
        song.extend([0; 6 * 4]);
        assert!(read(&song, b"RJP1\0\0abcde").is_none());
        let music = read(&song, b"RJP1\0\0abcdef").unwrap();
        assert!(music.songs.is_empty());
        let found: Vec<_> = music
            .samples
            .iter()
            .map(|sound| (sound.channels[0].as_slice(), sound.repeat))
            .collect();
        assert_eq!(found, [(&b"abcdef"[..], Some((2, 6))), (b"cdef", None)]);
    }
}
