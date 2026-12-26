//! The Amiga's sound hardware, as far as music needs it.
//!
//! Each of four voices plays 8-bit samples from memory by itself. A program
//! only sets its registers.

/// The frequency that sample periods count in, on a PAL Amiga.
pub const CLOCK: u64 = 3_546_895;
/// From one screen refresh to the next: 313 lines of 227 clocks.
pub const FRAME: u64 = 313 * 227;
pub const RATE: u32 = 44_100;

const MAX_VOLUME: u8 = 64;
/// The hardware cannot fetch samples any faster.
const MIN_PERIOD: u16 = 113;

#[derive(Default)]
pub struct Voice {
    /// The registers. The hardware reads the first two when a voice starts
    /// and each time it reaches the end, which is how a sound can repeat a
    /// part of itself.
    pub location: usize,
    pub words: u16,
    pub period: u16,
    pub volume: u8,

    playing: bool,
    position: usize,
    end: usize,
    /// How long until the next sample.
    clocks_left: u64,
}

impl Voice {
    pub fn start(&mut self) {
        self.playing = true;
        self.reload();
        self.clocks_left = self.sample_length();
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    fn reload(&mut self) {
        // The counter goes down before it is checked, so 0 is the maximum.
        let words = match self.words {
            0 => 0x1_0000,
            words => usize::from(words),
        };
        self.position = self.location;
        self.end = self.location + words * 2;
    }

    fn sample_length(&self) -> u64 {
        self.period.max(MIN_PERIOD).into()
    }

    /// The sum of the output over some clocks.
    fn advance(&mut self, memory: &[u8], mut clocks: u64) -> i64 {
        if !self.playing {
            return 0;
        }
        let volume = i64::from(self.volume.min(MAX_VOLUME));
        let mut sum = 0;
        while clocks > 0 {
            let sample = memory.get(self.position).map_or(0, |&byte| byte as i8);
            let step = clocks.min(self.clocks_left);
            sum += i64::from(sample) * volume * step as i64;
            clocks -= step;
            self.clocks_left -= step;
            if self.clocks_left == 0 {
                self.clocks_left = self.sample_length();
                self.position += 1;
                if self.position == self.end {
                    self.reload();
                }
            }
        }
        sum
    }
}

/// Collects the output of the voices as stereo sound.
#[derive(Default)]
pub struct Mixer {
    pub frames: Vec<[i16; 2]>,
    now: u64,
    /// The left and right output since the last frame.
    sums: [i64; 2],
}

impl Mixer {
    /// The number of clocks before a frame ends.
    fn end_of(frame: usize) -> u64 {
        (frame as u64 + 1) * CLOCK / u64::from(RATE)
    }

    /// Let the voices play. Each output frame is the average over its time,
    /// which avoids most of the noise of changing the rate.
    pub fn play(&mut self, voices: [&mut Voice; 4], memory: &[u8], clocks: u64) {
        let [a, b, c, d] = voices;
        let finish = self.now + clocks;
        while self.now < finish {
            let index = self.frames.len();
            let end = Self::end_of(index);
            let step = end.min(finish) - self.now;
            // The hardware sends voices 0 and 3 left, and 1 and 2 right.
            self.sums[0] += a.advance(memory, step) + d.advance(memory, step);
            self.sums[1] += b.advance(memory, step) + c.advance(memory, step);
            self.now += step;
            if self.now == end {
                let start = index.checked_sub(1).map_or(0, Self::end_of);
                let length = (end - start) as i64;
                // Two voices at full volume reach half the range.
                self.frames.push(
                    self.sums.map(|sum| {
                        (sum * 2 / length).clamp(i16::MIN.into(), i16::MAX.into()) as i16
                    }),
                );
                self.sums = [0; 2];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(voice: &mut Voice, memory: &[u8], samples: u64) -> i64 {
        voice.advance(memory, samples * u64::from(voice.period))
    }

    #[test]
    fn repeats_from_the_registers() {
        let memory = [1, 2, 3, 4, 10, 20];
        let mut voice = Voice {
            words: 2,
            period: 200,
            volume: 1,
            ..Voice::default()
        };
        assert_eq!(play(&mut voice, &memory, 4), 0);
        voice.start();
        assert_eq!(play(&mut voice, &memory, 1), 200);
        // These have no effect until the end.
        voice.location = 4;
        voice.words = 1;
        assert_eq!(play(&mut voice, &memory, 3), (2 + 3 + 4) * 200);
        assert_eq!(play(&mut voice, &memory, 4), (10 + 20) * 2 * 200);
    }

    #[test]
    fn mixes_to_the_right_length_and_sides() {
        let memory = [0x7F; 2];
        let mut voices = [(); 4].map(|()| Voice {
            words: 1,
            period: 400,
            volume: 64,
            ..Voice::default()
        });
        voices[0].start();
        voices[3].start();
        let mut mixer = Mixer::default();
        for _ in 0..50 {
            mixer.play(voices.each_mut(), &memory, CLOCK / 50);
        }
        assert_eq!(mixer.frames.len(), RATE as usize - 1);
        assert!(mixer.frames.iter().all(|frame| *frame == [127 * 64 * 4, 0]));
    }
}
