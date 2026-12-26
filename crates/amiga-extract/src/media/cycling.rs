//! Colour cycling, which moves the picture by changing only its palette.
//!
//! A range of colours rotates by one place at each step, while the pixels stay
//! the same. The ranges are in the `CRNG` chunks of Deluxe Paint and the `CCRT`
//! chunks of Graphicraft.

use super::iff;
use super::picture::{Colour, Picture, Pixels};
use crate::bytes::{u16_at, u32_at};

/// The unit of time, one screen of an NTSC Amiga.
pub const TICKS_PER_SECOND: u16 = 60;
/// A range with this rate takes a step at each tick.
const FULL_RATE: u32 = 1 << 14;
/// Deluxe Paint uses this rate for a range that is off, even if its flag says
/// that it is on.
const RATE_OFF: u16 = 36;

const ACTIVE: u16 = 1;
const REVERSE: u16 = 2;

/// As many as Deluxe Paint has.
const MAX_RANGES: usize = 16;
/// Ranges with different speeds may take very long to line up again.
const MAX_TICKS: u16 = 120 * TICKS_PER_SECOND;
const MAX_FRAMES: usize = 600;
/// For all frames together.
const MAX_PIXELS: usize = 1 << 26;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    low: usize,
    high: usize,
    reverse: bool,
    rate: u32,
}

/// What to show for some time.
pub struct Frame {
    /// The colour, as a number in the original palette, that each pixel value
    /// has now.
    pub colours: [u8; 256],
    pub ticks: u16,
}

/// Read the ranges that are switched on.
pub fn read_ranges(file: &[u8]) -> Vec<Range> {
    iff::chunks(file)
        .filter_map(|(id, chunk)| match id {
            b"CRNG" => read_crng(chunk),
            b"CCRT" => read_ccrt(chunk),
            _ => None,
        })
        .filter(|range| range.low < range.high && range.rate > 0)
        .take(MAX_RANGES)
        .collect()
}

fn read_crng(chunk: &[u8]) -> Option<Range> {
    let rate = u16_at(chunk, 2)?;
    let flags = u16_at(chunk, 4)?;
    (flags & ACTIVE != 0 && rate != RATE_OFF).then_some(Range {
        low: (*chunk.get(6)?).into(),
        high: (*chunk.get(7)?).into(),
        reverse: flags & REVERSE != 0,
        rate: u32::from(rate).min(FULL_RATE),
    })
}

fn read_ccrt(chunk: &[u8]) -> Option<Range> {
    let direction = u16_at(chunk, 0)? as i16;
    let seconds = u64::from(u32_at(chunk, 4)?);
    let step = seconds * 1_000_000 + u64::from(u32_at(chunk, 8)?);
    let tick = 1_000_000 / u64::from(TICKS_PER_SECOND);
    let rate = u64::from(FULL_RATE) * tick / step.max(tick);
    (direction != 0).then_some(Range {
        low: chunk[2].into(),
        high: chunk[3].into(),
        reverse: direction < 0,
        rate: rate as u32,
    })
}

/// Work out the frames of one loop, or return `None` if nothing would move.
///
/// The loop ends when every range is back where it started. If that takes too
/// long, it ends early and jumps.
pub fn animate(picture: &Picture, ranges: &[Range]) -> Option<Vec<Frame>> {
    // In hold-and-modify pictures, a pixel can depend on those before it.
    let Pixels::Indexed { palette, data } = &picture.pixels else {
        return None;
    };
    let max_frames = MAX_FRAMES.min(MAX_PIXELS / data.len().max(1));
    // The second half of a half-brite palette follows the first.
    let registers = if is_half_brite(palette) {
        palette.len() / 2
    } else {
        palette.len()
    };
    let mut used = [false; 256];
    for &value in data {
        used[usize::from(value)] = true;
    }
    let mut ranges = visible_ranges(ranges, registers, &used);

    let mut colours: [u8; 256] = std::array::from_fn(|index| index as u8);
    let look = |colours: &[u8; 256]| -> Vec<Colour> {
        (0..palette.len())
            .filter(|&value| used[value])
            .map(|value| palette[usize::from(colours[value])])
            .collect()
    };
    let original = look(&colours);
    let mut current = original.clone();
    // A range is back at its start after this many steps, or fewer if its
    // colours repeat.
    let mut steps_left: Vec<_> = ranges
        .iter()
        .map(|range| repeats_after(&palette[range.low..=range.high]))
        .collect();
    // Half a step ahead, so that times are rounded to the nearest tick.
    let mut progress: Vec<_> = ranges.iter().map(|range| range.rate / 2).collect();

    let mut frames = vec![Frame { colours, ticks: 0 }];
    let mut start = 0;
    for tick in 1..=MAX_TICKS {
        let mut stepped = false;
        for (index, range) in ranges.iter_mut().enumerate() {
            progress[index] += range.rate;
            if progress[index] < FULL_RATE {
                continue;
            }
            progress[index] -= FULL_RATE;
            steps_left[index] = steps_left[index].saturating_sub(1);
            stepped = true;
            for bank in (0..palette.len()).step_by(registers) {
                let cycle = &mut colours[bank + range.low..=bank + range.high];
                if range.reverse {
                    cycle.rotate_left(1);
                } else {
                    cycle.rotate_right(1);
                }
            }
        }
        if !stepped && tick < MAX_TICKS {
            continue;
        }
        let next = look(&colours);
        let complete = next == original && steps_left.iter().all(|&steps| steps == 0);
        let ends = complete || tick == MAX_TICKS;
        if next == current && !ends {
            continue;
        }
        if let Some(frame) = frames.last_mut() {
            frame.ticks = tick - start;
        }
        if ends || frames.len() >= max_frames {
            break;
        }
        frames.push(Frame { colours, ticks: 0 });
        current = next;
        start = tick;
    }
    (frames.len() > 1).then_some(frames)
}

/// Leave out the ranges that no pixel uses.
fn visible_ranges(ranges: &[Range], registers: usize, used: &[bool; 256]) -> Vec<Range> {
    let mut visible: Vec<_> = (0..registers)
        .map(|value| used[value] || used.get(value + registers) == Some(&true))
        .collect();
    let exists = |range: &&Range| range.high < registers;
    // Colours can move from one range to another if they overlap.
    for _ in ranges {
        for range in ranges.iter().filter(exists) {
            let cycle = &mut visible[range.low..=range.high];
            if cycle.contains(&true) {
                cycle.fill(true);
            }
        }
    }
    let ranges = ranges.iter().filter(exists);
    ranges.filter(|range| visible[range.low]).cloned().collect()
}

fn is_half_brite(palette: &[Colour]) -> bool {
    let (normal, dark) = palette.split_at(palette.len() / 2);
    let halves = normal.iter().map(|colour| colour.map(|level| level / 2));
    palette.len() == 64 && halves.eq(dark.iter().copied())
}

/// How far must the colours rotate to look the same again?
fn repeats_after(colours: &[Colour]) -> usize {
    let same = |&steps: &usize| {
        let (start, end) = colours.split_at(steps);
        end.iter().chain(start).eq(colours)
    };
    (1..colours.len()).find(same).unwrap_or(colours.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut file = b"FORM\0\0\0\0ILBM".to_vec();
        file.extend(id);
        file.extend((data.len() as u32).to_be_bytes());
        file.extend(data);
        file
    }

    fn range(low: usize, high: usize, rate: u32) -> Range {
        Range {
            low,
            high,
            reverse: false,
            rate,
        }
    }

    /// Different colours, and one pixel of each value.
    fn picture(colours: usize) -> Picture {
        Picture {
            width: colours,
            height: 1,
            pixels: Pixels::Indexed {
                palette: (0..colours).map(|index| [index as u8, 0, 200]).collect(),
                data: (0..colours).map(|index| index as u8).collect(),
            },
        }
    }

    fn times(frames: &[Frame]) -> Vec<u16> {
        frames.iter().map(|frame| frame.ticks).collect()
    }

    #[test]
    fn reads_both_chunks() {
        let read = |id, data: &[u8]| read_ranges(&chunk(id, data));
        let crng = |rate, flags| read(b"CRNG", &[0, 0, rate, 0, 0, flags, 2, 5]);
        assert_eq!(crng(0x10, 1), [range(2, 5, 0x1000)]);
        assert_eq!(
            crng(0x10, 3),
            [Range {
                reverse: true,
                ..range(2, 5, 0x1000)
            }]
        );
        assert_eq!(crng(0x7F, 1), [range(2, 5, FULL_RATE)]);
        assert_eq!(crng(0x10, 2), []);
        assert_eq!(crng(0, 1), []);
        assert_eq!(read(b"CRNG", &[0, 0, 0, 36, 0, 1, 2, 5]), []);
        assert_eq!(read(b"CRNG", &[0, 0, 16, 0, 0, 1, 5, 5]), []);
        assert_eq!(read(b"CRNG", &[0, 0, 16]), []);

        // Half a second, which is 30 ticks.
        let mut ccrt = [0xFF, 0xFF, 2, 5, 0, 0, 0, 0, 0, 7, 0xA1, 0x20, 0, 0];
        let [range] = &read(b"CCRT", &ccrt)[..] else {
            panic!("no range");
        };
        assert!(range.reverse && range.rate == FULL_RATE / 30);
        ccrt[..2].fill(0);
        assert_eq!(read(b"CCRT", &ccrt), []);
    }

    #[test]
    fn colours_move_up_and_loop() {
        // Ten steps in a second, as Deluxe Paint writes it.
        let frames = animate(&picture(4), &[range(1, 3, 2730)]).unwrap();
        assert_eq!(times(&frames), [6, 6, 6]);
        assert_eq!(frames[0].colours[..4], [0, 1, 2, 3]);
        assert_eq!(frames[1].colours[..4], [0, 3, 1, 2]);
        assert_eq!(frames[2].colours[..4], [0, 2, 3, 1]);

        let back = Range {
            reverse: true,
            ..range(1, 3, 2730)
        };
        let frames = animate(&picture(4), &[back]).unwrap();
        assert_eq!(frames[1].colours[..4], [0, 2, 3, 1]);
    }

    #[test]
    fn waits_for_every_range() {
        // Two colours at each tick, and two at every fourth.
        let ranges = [range(0, 1, FULL_RATE), range(2, 3, FULL_RATE / 4)];
        let frames = animate(&picture(4), &ranges).unwrap();
        // The second is back at tick 8 and nothing is out of place.
        let total: u16 = times(&frames).iter().sum();
        assert_eq!(total, 8);
        assert!(frames.iter().any(|frame| frame.colours[2] == 3));
    }

    #[test]
    fn half_brite_colours_follow() {
        let mut picture = picture(64);
        let Pixels::Indexed { palette, .. } = &mut picture.pixels else {
            unreachable!();
        };
        for index in 0..32 {
            palette[index][0] *= 2;
            palette[index + 32] = palette[index].map(|level| level / 2);
        }
        let frames = animate(&picture, &[range(1, 2, FULL_RATE)]).unwrap();
        assert_eq!(frames[1].colours[1..3], [2, 1]);
        assert_eq!(frames[1].colours[33..35], [34, 33]);
        // There are only 32 colours to cycle.
        assert!(animate(&picture, &[range(33, 34, FULL_RATE)]).is_none());
    }

    #[test]
    fn stops_in_time() {
        // These would line up only after hours.
        let ranges = [range(0, 12, 997), range(13, 29, 1009), range(30, 63, 1013)];
        let frames = animate(&picture(64), &ranges).unwrap();
        assert!(frames.len() <= MAX_FRAMES);
        let total: u16 = times(&frames).iter().sum();
        assert!(total <= MAX_TICKS && !times(&frames).contains(&0));
    }

    #[test]
    fn ignores_ranges_without_effect() {
        let mut picture = picture(8);
        let Pixels::Indexed { palette, data } = &mut picture.pixels else {
            unreachable!();
        };
        data.fill(1);
        palette[4] = palette[5];
        // No pixel uses these, and there are only 8 colours.
        assert!(animate(&picture, &[range(2, 3, 2730), range(1, 8, 2730)]).is_none());
        // The pixels use the first range, which takes colours from the second.
        let frames = animate(&picture, &[range(1, 2, 2730), range(2, 3, 2730)]).unwrap();
        assert!(frames.iter().any(|frame| frame.colours[1] == 3));
        // The colours are the same.
        let Pixels::Indexed { data, .. } = &mut picture.pixels else {
            unreachable!();
        };
        data.fill(4);
        assert!(animate(&picture, &[range(4, 5, 2730)]).is_none());
    }
}
