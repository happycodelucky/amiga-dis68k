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

const FORMAT_PCM: u16 = 1;
const MIDDLE_C: u32 = 60;

pub fn write(sound: &Sound) -> Vec<u8> {
    let channels = sound.channels.len();
    let length = sound.channels.iter().map(Vec::len).min().unwrap_or(0);
    // 8-bit samples in a WAV file are unsigned.
    let samples: Vec<u8> = (0..length)
        .flat_map(|index| {
            sound
                .channels
                .iter()
                .map(move |samples| samples[index] ^ 0x80)
        })
        .collect();

    let mut format = Vec::new();
    format.extend(FORMAT_PCM.to_le_bytes());
    format.extend((channels as u16).to_le_bytes());
    format.extend(sound.rate.to_le_bytes());
    format.extend((sound.rate * channels as u32).to_le_bytes());
    format.extend((channels as u16).to_le_bytes());
    format.extend(8u16.to_le_bytes());

    let mut contents = b"WAVE".to_vec();
    add_chunk(&mut contents, b"fmt ", &format);
    add_chunk(&mut contents, b"data", &samples);
    if let Some((start, end)) = sound
        .repeat
        .filter(|&(start, end)| start < end && end <= length)
    {
        let nanoseconds = 1_000_000_000 / sound.rate.max(1);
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
