//! Music by Richard Joseph's player, which keeps a song and its instruments
//! in separate files.
//!
//! The song has a table that says where each instrument's samples are. Only
//! the samples are read here, not the notes.

use std::collections::BTreeSet;

use super::wav::Sound;
use crate::bytes::{slice, u16_at, u32_at};

const SONG_MAGIC: &[u8] = b"RJP1SMOD";
const INSTRUMENTS_MAGIC: &[u8] = b"RJP1";
const INSTRUMENT: usize = 32;

/// The player changes the rate for each note, so there is no single right one.
/// This is the usual choice, note C-2 on a PAL Amiga.
const RATE: u32 = 8287;

pub fn is_song(data: &[u8]) -> bool {
    data.starts_with(SONG_MAGIC)
}

pub fn is_instruments(data: &[u8]) -> bool {
    data.starts_with(INSTRUMENTS_MAGIC) && !is_song(data)
}

/// The different sounds that a song uses, in the order of the samples.
///
/// Returns `None` if any of them is outside the file, which means that these
/// instruments belong to another song.
pub fn read(song: &[u8], instruments: &[u8]) -> Option<Vec<Sound>> {
    let table_size = u32_at(song, SONG_MAGIC.len())? as usize;
    let table = slice(song, SONG_MAGIC.len() + 4, table_size)?;
    let samples = instruments.get(INSTRUMENTS_MAGIC.len()..)?;

    // Several instruments can share samples, at different volumes.
    let mut parts = BTreeSet::new();
    for instrument in table.as_chunks::<INSTRUMENT>().0 {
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
    let sounds: Vec<Sound> = parts
        .into_iter()
        .map(|(start, length, repeat)| {
            Some(Sound {
                rate: RATE,
                channels: vec![slice(samples, start, length)?.to_vec()],
                repeat,
            })
        })
        .collect::<Option<_>>()?;
    (!sounds.is_empty()).then_some(sounds)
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
        assert!(read(&song, b"RJP1\0\0abcde").is_none());
        let sounds = read(&song, b"RJP1\0\0abcdef").unwrap();
        let found: Vec<_> = sounds
            .iter()
            .map(|sound| (sound.channels[0].as_slice(), sound.repeat))
            .collect();
        assert_eq!(found, [(&b"abcdef"[..], Some((2, 6))), (b"cdef", None)]);
    }
}
