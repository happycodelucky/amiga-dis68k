//! Writes WAV files.

/// A sampled sound with 8-bit signed samples, as the Amiga plays them.
#[derive(Debug, PartialEq, Eq)]
pub struct Sound {
    /// Samples in a second.
    pub rate: u32,
    /// One list for each channel, all of the same length.
    pub channels: Vec<Vec<u8>>,
    /// The part to repeat, as the first sample and the one after the last.
    pub repeat: Option<(usize, usize)>,
}

/// Stereo sound with 16-bit samples.
#[derive(Debug, PartialEq, Eq)]
pub struct Recording {
    /// Frames in a second.
    pub rate: u32,
    /// The left and right samples.
    pub frames: Vec<[i16; 2]>,
    /// As in [`Sound`].
    pub repeat: Option<(usize, usize)>,
}

const FORMAT_PCM: u16 = 1;
const MIDDLE_C: u32 = 60;

pub fn write(sound: &Sound) -> Vec<u8> {
    let length = sound.channels.iter().map(Vec::len).min().unwrap_or(0);
    // 8-bit samples in a WAV file are unsigned.
    let samples: Vec<u8> = (0..length)
        .flat_map(|index| {
            let channels = sound.channels.iter();
            channels.map(move |samples| samples[index] ^ 0x80)
        })
        .collect();
    let channels = sound.channels.len() as u16;
    write_file(sound.rate, channels, 1, &samples, sound.repeat)
}

pub fn write_recording(recording: &Recording) -> Vec<u8> {
    let samples: Vec<u8> = recording
        .frames
        .iter()
        .flatten()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    write_file(recording.rate, 2, 2, &samples, recording.repeat)
}

fn write_file(
    rate: u32,
    channels: u16,
    sample_size: u16,
    samples: &[u8],
    repeat: Option<(usize, usize)>,
) -> Vec<u8> {
    let frame_size = channels * sample_size;
    let length = samples.len() / usize::from(frame_size.max(1));

    let mut format = Vec::new();
    format.extend(FORMAT_PCM.to_le_bytes());
    format.extend(channels.to_le_bytes());
    format.extend(rate.to_le_bytes());
    format.extend((rate * u32::from(frame_size)).to_le_bytes());
    format.extend(frame_size.to_le_bytes());
    format.extend((sample_size * 8).to_le_bytes());

    let mut contents = b"WAVE".to_vec();
    add_chunk(&mut contents, b"fmt ", &format);
    add_chunk(&mut contents, b"data", samples);
    if let Some((start, end)) = repeat.filter(|&(start, end)| start < end && end <= length) {
        let nanoseconds = 1_000_000_000 / rate.max(1);
        let fields = [
            // Manufacturer, product, sample length, note, tuning, and two for
            // time codes. Then one loop, with no extra data.
            [0, 0, nanoseconds, MIDDLE_C, 0, 0, 0, 1, 0].as_slice(),
            // Its number, direction, first and last sample, fraction, and how
            // often to play it. 0 is forever.
            &[0, 0, start as u32, end as u32 - 1, 0, 0],
        ]
        .concat();
        let sampler: Vec<u8> = fields
            .iter()
            .flat_map(|field| field.to_le_bytes())
            .collect();
        add_chunk(&mut contents, b"smpl", &sampler);
    }
    let mut file = Vec::new();
    add_chunk(&mut file, b"RIFF", &contents);
    file
}

fn add_chunk(file: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    file.extend(id);
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    if !data.len().is_multiple_of(2) {
        file.push(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaves_channels() {
        let file = write(&Sound {
            rate: 8000,
            channels: vec![vec![0, 0x7F], vec![0x80, 0xFF]],
            repeat: None,
        });
        assert_eq!(file.len(), 48);
        assert_eq!(file[4..8], 40u32.to_le_bytes());
        assert_eq!(file[28..32], 16000u32.to_le_bytes());
        assert_eq!(file[44..], [0x80, 0x00, 0xFF, 0x7F]);
    }

    #[test]
    fn writes_16_bits_in_stereo() {
        let file = write_recording(&Recording {
            rate: 44100,
            frames: vec![[1, -2]],
            repeat: Some((0, 1)),
        });
        assert_eq!(file[28..32], (44100 * 4u32).to_le_bytes());
        assert_eq!(file[32..36], [4, 0, 16, 0]);
        assert_eq!(file[44..52], [1, 0, 0xFE, 0xFF, b's', b'm', b'p', b'l']);
    }

    #[test]
    fn repeats_only_inside_the_sound() {
        let mut sound = Sound {
            rate: 8000,
            channels: vec![vec![0; 10]],
            repeat: Some((4, 10)),
        };
        let has_loop = |sound: &Sound| write(sound).windows(4).any(|id| id == b"smpl");
        assert!(has_loop(&sound));
        sound.repeat = Some((4, 11));
        assert!(!has_loop(&sound));
    }
}
