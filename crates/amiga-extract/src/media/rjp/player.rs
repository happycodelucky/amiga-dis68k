//! Plays songs.
//!
//! This does what the player in Cannon Fodder does, step by step, including
//! the order in which it does them. The game runs it once for each frame.

use std::collections::{HashMap, HashSet};

use super::{Song, INSTRUMENT};
use crate::bytes::{slice, u16_at, u32_at};
use crate::media::paula::{Mixer, Voice, FRAME, RATE};
use crate::media::wav::Recording;

/// The player can start no song with a higher number.
const MAX_SONGS: usize = 64;
const FRAMES_PER_SECOND: usize = 50;
/// How much to play of all the songs in a file together. It is only a limit
/// for damaged files.
const MAX_FRAMES: usize = 40 * 60 * FRAMES_PER_SECOND;
/// How long the last notes can sound after the end of a song.
const TAIL_FRAMES: usize = 2 * FRAMES_PER_SECOND;
/// More commands than this without a note is an endless loop.
const MAX_COMMANDS: usize = 1000;

/// Hardware periods for three octaves. A note is an offset into this in bytes.
const PERIODS: [u16; 36] = [
    453, 480, 508, 538, 570, 604, 640, 678, 720, 762, 808, 856, //
    226, 240, 254, 269, 285, 302, 320, 339, 360, 381, 404, 428, //
    113, 120, 127, 135, 143, 151, 160, 170, 180, 190, 202, 214,
];

/// Play every song that makes a sound. A song can be listed more than once, but
/// is only played for the first.
pub fn render_all(song: &Song, instruments: &[u8]) -> Vec<(usize, Recording)> {
    let mut frames_left = MAX_FRAMES;
    let mut played = HashSet::new();
    let songs = song.songs.as_chunks::<4>().0.iter().take(MAX_SONGS);
    songs
        .enumerate()
        .filter(|(_, sequences)| played.insert(**sequences))
        .filter_map(|(number, sequences)| {
            let recording = render(song, instruments, *sequences, &mut frames_left);
            (!recording.frames.is_empty()).then_some((number, recording))
        })
        .collect()
}

/// Play a song until it ends, or until each voice has played everything it has.
///
/// The voices of some songs repeat after different times. Together they would
/// take up to hours to get back to the same place, so then the result has no
/// point to repeat from.
fn render(
    song: &Song,
    instruments: &[u8],
    sequences: [u8; 4],
    frames_left: &mut usize,
) -> Recording {
    let mut player = Player {
        song,
        memory: instruments.to_vec(),
        channels: sequences.map(|sequence| Channel::new(song, sequence)),
    };
    let mut mixer = Mixer::default();
    // The output so far at each state of the channels.
    let mut seen = HashMap::new();
    let mut seen_by_voice = [(); 4].map(|()| HashSet::new());
    let mut finished = [false; 4];
    let mut repeat = None;
    let mut tail = TAIL_FRAMES;
    while tail > 0 && *frames_left > 0 {
        let states = player.channels.each_ref().map(Channel::state);
        for (index, channel) in player.channels.iter().enumerate() {
            finished[index] |= !channel.active || !seen_by_voice[index].insert(states[index]);
        }
        let start = seen.insert(states, mixer.frames.len());
        if player.channels.iter().all(|channel| !channel.active) {
            tail -= 1;
        } else if finished == [true; 4] {
            repeat = start.map(|start| (start, mixer.frames.len()));
            break;
        }
        *frames_left -= 1;
        player.tick();
        let voices = player.channels.each_mut().map(|c| &mut c.voice);
        mixer.play(voices, &player.memory, FRAME);
    }

    let mut frames = mixer.frames;
    match frames.iter().rposition(|frame| *frame != [0; 2]) {
        None => frames.clear(),
        Some(last) if tail == 0 => frames.truncate(last + 1),
        Some(_) => {}
    }
    Recording {
        rate: RATE,
        frames,
        repeat,
    }
}

struct Player<'a> {
    song: &'a Song<'a>,
    /// The instruments. The player changes them.
    memory: Vec<u8>,
    channels: [Channel; 4],
}

impl Player<'_> {
    fn tick(&mut self) {
        for channel in &mut self.channels {
            if channel.active {
                channel.start_voice();
                channel.play_pattern(self.song, &mut self.memory);
                channel.update_volume(&self.memory);
                channel.update_period(&self.memory);
            }
        }
    }
}

/// Which part of its envelope a note is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Release,
    Hold,
}

/// A table that changes the volume or period again and again.
#[derive(Default)]
struct Modulation {
    /// Where it is among the instruments, or 0 if there is none.
    table: usize,
    position: usize,
    restart: usize,
    end: usize,
}

impl Modulation {
    fn next(&mut self, memory: &[u8]) -> Option<i32> {
        if self.table == 0 {
            return None;
        }
        let value = memory.get(self.table + self.position).copied();
        self.position += 1;
        if self.position == self.end {
            self.position = self.restart;
        }
        Some((value.unwrap_or(0) as i8).into())
    }
}

/// Everything that decides which notes come next.
type State = (bool, usize, usize, [u8; 4]);

struct Channel {
    voice: Voice,
    active: bool,
    /// The next byte of the sequence and of the pattern.
    sequence: usize,
    pattern: usize,
    /// How many frames a step takes, and how many are left.
    speed: u8,
    speed_left: u8,
    /// The same for the steps of a note.
    duration: u8,
    duration_left: u8,

    /// 0 until the first one is chosen.
    instrument: u8,
    base: usize,
    repeat_start: u16,
    repeat_words: u16,
    instrument_volume: i16,
    vibrato: Modulation,
    tremolo: Modulation,

    /// Starting a sound takes three frames, because the hardware needs time
    /// to notice each change.
    start_next: bool,
    repeat_next: bool,

    period: u16,
    slide: i32,
    slide_step: i32,
    slide_left: u8,

    stage: Stage,
    /// The six bytes that describe the envelope: the first volume, the volume
    /// after the attack, the time to reach it, the volume to hold, the time to
    /// reach that, and the time to fade out.
    envelope: [u8; 6],
    level: u8,
    target: u8,
    change: i8,
    steps: u8,
    steps_left: u8,
    volume: i16,
}

impl Channel {
    fn new(song: &Song, number: u8) -> Self {
        let mut channel = Channel {
            voice: Voice::default(),
            active: false,
            sequence: 0,
            pattern: 0,
            speed: 6,
            speed_left: 1,
            duration: 0,
            duration_left: 1,
            instrument: 0,
            base: 0,
            repeat_start: 0,
            repeat_words: 0,
            instrument_volume: 0,
            vibrato: Modulation::default(),
            tremolo: Modulation::default(),
            start_next: false,
            repeat_next: false,
            period: 0,
            slide: 0,
            slide_step: 0,
            slide_left: 0,
            stage: Stage::Hold,
            envelope: [0; 6],
            level: 0,
            target: 0,
            change: 0,
            steps: 0,
            steps_left: 0,
            volume: 0,
        };
        if number != 0 {
            channel.active = channel.first_pattern(song, number).is_some();
        }
        channel
    }

    fn first_pattern(&mut self, song: &Song, number: u8) -> Option<()> {
        self.sequence = offset(song.sequence_offsets, number)?;
        let pattern = *song.sequences.get(self.sequence)?;
        self.sequence += 1;
        self.pattern = offset(song.pattern_offsets, pattern)?;
        Some(())
    }

    fn state(&self) -> State {
        let counters = [
            self.speed,
            self.speed_left,
            self.duration,
            self.duration_left,
        ];
        (self.active, self.sequence, self.pattern, counters)
    }

    /// Finish starting the sound that an earlier frame chose.
    fn start_voice(&mut self) {
        if std::mem::take(&mut self.repeat_next) {
            self.voice.location = self.base + usize::from(self.repeat_start) * 2;
            self.voice.words = self.repeat_words;
        }
        if std::mem::take(&mut self.start_next) {
            self.repeat_next = true;
            self.voice.start();
        }
    }

    fn play_pattern(&mut self, song: &Song, memory: &mut [u8]) {
        self.speed_left = self.speed_left.wrapping_sub(1);
        if self.speed_left != 0 {
            return;
        }
        self.duration_left = self.duration_left.wrapping_sub(1);
        if self.duration_left == 0 {
            if self.run_commands(song, memory).is_none() {
                self.active = false;
            }
            self.duration_left = self.duration;
        }
        self.speed_left = self.speed;
    }

    /// Run commands up to the next note or rest. Returns `None` at the end of
    /// the song, and if the song is damaged.
    fn run_commands(&mut self, song: &Song, memory: &mut [u8]) -> Option<()> {
        for _ in 0..MAX_COMMANDS {
            match self.pattern_byte(song)? {
                note @ 0..0x80 => {
                    let period = *PERIODS.get(usize::from(note) / 2)?;
                    self.start_note(song, memory, period);
                    return Some(());
                }
                0x80 => {
                    self.duration = 1;
                    let pattern = self.next_pattern(song)?;
                    self.pattern = offset(song.pattern_offsets, pattern)?;
                }
                0x81 => {
                    self.stage = Stage::Release;
                    self.fade(self.level, 0, self.envelope[5]);
                    return Some(());
                }
                0x82 => self.speed = self.pattern_byte(song)?,
                0x83 => self.duration = self.pattern_byte(song)?,
                0x84 => {
                    let number = self.pattern_byte(song)?;
                    if number != 0 && number != self.instrument {
                        self.set_instrument(song, number)?;
                    }
                }
                0x85 => self.instrument_volume = self.pattern_byte(song)?.into(),
                0x86 => {
                    self.slide_left = self.pattern_byte(song)?;
                    let mut step = [0; 4];
                    for byte in &mut step {
                        *byte = self.pattern_byte(song)?;
                    }
                    self.slide_step = i32::from_be_bytes(step);
                    self.slide = 0;
                }
                0x87 => return Some(()),
                _ => return None,
            }
        }
        None
    }

    fn pattern_byte(&mut self, song: &Song) -> Option<u8> {
        let byte = *song.patterns.get(self.pattern)?;
        self.pattern += 1;
        Some(byte)
    }

    /// The number of the next pattern, or `None` at the end of the song.
    fn next_pattern(&mut self, song: &Song) -> Option<u8> {
        for _ in 0..MAX_COMMANDS {
            let pattern = *song.sequences.get(self.sequence)?;
            self.sequence += 1;
            if pattern != 0 {
                return Some(pattern);
            }
            // After a zero comes how far to go back, or a negative number and
            // the sequence to go to.
            match *song.sequences.get(self.sequence)? {
                0 => return None,
                back @ 1..0x80 => self.sequence = self.sequence.checked_sub(back.into())?,
                _ => {
                    let number = *song.sequences.get(self.sequence + 1)?;
                    self.sequence = offset(song.sequence_offsets, number)?;
                }
            }
        }
        None
    }

    fn set_instrument(&mut self, song: &Song, number: u8) -> Option<()> {
        let start = usize::from(number) * INSTRUMENT;
        let entry = slice(song.instruments, start, INSTRUMENT)?;
        let long = |offset| u32_at(entry, offset).map_or(0, |value| value as usize);
        let word = |offset| u16_at(entry, offset).unwrap_or(0);
        let modulation = |table, words| Modulation {
            table: long(table),
            position: 0,
            restart: usize::from(word(words)) * 2,
            end: usize::from(word(words + 2)) * 2,
        };
        self.instrument = number;
        self.base = long(0);
        self.repeat_start = word(20);
        self.repeat_words = word(22);
        self.instrument_volume = word(14) as i16;
        self.vibrato = modulation(4, 24);
        self.tremolo = modulation(8, 28);
        Some(())
    }

    fn start_note(&mut self, song: &Song, memory: &mut [u8], period: u16) {
        self.period = period;
        self.slide = 0;
        let start = usize::from(self.instrument) * INSTRUMENT;
        let entry = slice(song.instruments, start, INSTRUMENT).unwrap_or(&[0; INSTRUMENT]);
        let word = |offset| u16_at(entry, offset).unwrap_or(0);

        self.envelope = slice(song.envelopes, word(12).into(), 6)
            .and_then(|envelope| envelope.try_into().ok())
            .unwrap_or_default();
        self.stage = Stage::Attack;
        let [first, peak, time, ..] = self.envelope;
        self.fade(first, peak, time);

        self.voice.stop();
        self.voice.location = self.base + usize::from(word(16)) * 2;
        self.voice.words = word(18);
        // The first word becomes silent, so that a sound which does not repeat
        // can go on to play that word for ever.
        if let Some(word) = memory.get_mut(self.voice.location..self.voice.location + 2) {
            word.fill(0);
        }
        self.start_next = true;
    }

    fn fade(&mut self, from: u8, to: u8, time: u8) {
        self.target = to;
        self.change = to.wrapping_sub(from) as i8;
        self.steps = time;
        self.steps_left = time;
    }

    fn update_volume(&mut self, memory: &[u8]) {
        // At the end of a release, the last volume goes round once more.
        if !self.update_envelope() {
            self.volume = self.level.into();
        }
        if let Some(value) = self.tremolo.next(memory) {
            let change = (value * i32::from(self.volume)) as i16 >> 7;
            self.volume = self.volume.wrapping_add(change);
        }
        self.volume = (i32::from(self.volume) * i32::from(self.instrument_volume)) as i16 >> 6;
        self.voice.volume = self.volume.clamp(0, 64) as u8;
    }

    /// Work out the next level. Returns true if a release has just ended.
    fn update_envelope(&mut self) -> bool {
        if self.stage == Stage::Hold {
            return false;
        }
        let missing = match self.steps {
            0 => 0,
            steps => i32::from(self.change) * i32::from(self.steps_left) / i32::from(steps),
        };
        self.level = self.target.wrapping_sub(missing as u8);
        if let Some(left) = self.steps_left.checked_sub(1) {
            self.steps_left = left;
            return false;
        }
        let ended = self.stage;
        self.stage = Stage::Hold;
        if ended == Stage::Attack {
            self.stage = Stage::Decay;
            let [_, peak, _, hold, time, _] = self.envelope;
            self.fade(peak, hold, time);
        }
        ended == Stage::Release
    }

    fn update_period(&mut self, memory: &[u8]) {
        let mut period = self.period;
        if let Some(value) = self.vibrato.next(memory) {
            let mut change = -((value * i32::from(self.period)) >> 7) as i16;
            // An octave up is half the period, and down is double.
            if change < 0 {
                change >>= 1;
            }
            period = period.wrapping_add_signed(change);
        }
        if self.slide_left > 0 {
            self.slide_left -= 1;
            self.slide = self.slide.wrapping_add(self.slide_step);
        }
        self.voice.period = period.wrapping_add_signed((self.slide >> 16) as i16);
    }
}

fn offset(table: &[u8], index: u8) -> Option<usize> {
    Some(u32_at(table, usize::from(index) * 4)? as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::paula::CLOCK;

    /// Silence for the first word, and then a level of 0x40 that repeats.
    const SAMPLES: [u8; 8] = [0x40; 8];
    /// Choose the instrument, play for 2 steps, and be silent for 2.
    const PATTERN: &[u8] = &[0x83, 2, 0x84, 1, 24, 0x81, 0x80];

    fn play(songs: &[u8], sequence: &[u8], pattern: &[u8]) -> Vec<(usize, Recording)> {
        let mut instruments = [0; INSTRUMENT * 2];
        let words = [64, 0, 1, 1, 3u16].map(u16::to_be_bytes).concat();
        instruments[INSTRUMENT + 14..INSTRUMENT + 24].copy_from_slice(&words);
        // Sequence 0 and pattern 0 are never used.
        let offsets = [0; 8];
        let song = Song {
            instruments: &instruments,
            envelopes: &[64, 64, 1, 64, 1, 0],
            songs,
            sequence_offsets: &offsets,
            pattern_offsets: &offsets,
            sequences: sequence,
            patterns: pattern,
        };
        render_all(&song, &SAMPLES)
    }

    fn output_frames(ticks: u64) -> usize {
        (ticks * FRAME * u64::from(RATE) / CLOCK) as usize
    }

    #[test]
    fn plays_to_the_end() {
        let songs = play(&[0, 0, 0, 0, 1, 0, 0, 0], &[1, 0, 0], PATTERN);
        let [(1, song)] = songs.as_slice() else {
            panic!("expected only song 1");
        };
        assert_eq!(song.repeat, None);
        // The sound starts one tick late, and the part that repeats another
        // tick later. A step is 6 ticks, and the volume stays for one more at
        // the end of a release.
        assert_eq!(song.frames.len(), output_frames(13) + 1);
        let start = output_frames(2);
        assert!(song.frames[..start].iter().all(|frame| *frame == [0; 2]));
        let loud = &song.frames[start + 20..output_frames(13)];
        assert!(loud.iter().all(|frame| *frame == [0x40 * 64 * 2, 0]));
    }

    #[test]
    fn finds_where_a_song_repeats() {
        // Go back to the start of the sequence.
        let songs = play(&[1, 0, 0, 0], &[1, 0, 2], PATTERN);
        let (start, end) = songs[0].1.repeat.unwrap();
        assert_eq!(end, songs[0].1.frames.len());
        assert!((end - start).abs_diff(output_frames(24)) <= 1);
    }

    #[test]
    fn plays_equal_songs_once() {
        let songs = play(&[1, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0], &[1, 0, 0], PATTERN);
        let numbers: Vec<_> = songs.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, [0, 2]);
    }

    #[test]
    fn survives_damage() {
        // An endless loop without notes, a missing pattern, an unknown
        // command and an unknown instrument.
        assert!(play(&[1, 0, 0, 0], &[1, 0, 2], &[0x80]).is_empty());
        assert!(play(&[1, 0, 0, 0], &[9], PATTERN).is_empty());
        assert!(play(&[1, 0, 0, 0], &[1], &[0x90]).is_empty());
        assert!(play(&[1, 0, 0, 0], &[1], &[0x84, 9, 24]).is_empty());
    }

    #[test]
    fn changes_the_period() {
        let song = Song {
            instruments: &[],
            envelopes: &[],
            songs: &[],
            sequence_offsets: &[],
            pattern_offsets: &[],
            sequences: &[],
            patterns: &[],
        };
        let mut channel = Channel::new(&song, 0);
        channel.period = 400;
        channel.vibrato = Modulation {
            table: 1,
            position: 0,
            restart: 1,
            end: 3,
        };
        channel.slide_step = 0x0001_8000;
        channel.slide_left = 2;
        let memory = [0, 0, 64, 0xC0];
        let periods = [(); 4].map(|()| {
            channel.update_period(&memory);
            channel.voice.period
        });
        // Up is half as far as down. The slide adds 1.5 twice.
        assert_eq!(periods, [401, 303, 603, 303]);
    }
}
