//! Palettes as AmigaOS 3 takes them: 32 bits each for red, green and blue.
//!
//! The hardware only uses the first eight bits, so programs leave the others
//! empty or repeat the same byte.

use super::picture::Colour;

const COLOUR_SIZE: usize = 12;
const SIZES: std::ops::RangeInclusive<usize> = 16..=256;
/// These files were made with an assembler. Some still have its mark for the
/// end of a hunk, and anything can follow that.
const HUNK_END: [u8; 4] = [0, 0, 3, 0xF2];

/// Read a file with nothing but a palette, or return `None` if this is
/// something else.
pub fn read(data: &[u8]) -> Option<Vec<Colour>> {
    let (chunks, rest) = data.as_chunks::<COLOUR_SIZE>();
    let end = chunks.iter().position(|chunk| chunk.starts_with(&HUNK_END));
    if end.is_none() && !rest.is_empty() && rest != HUNK_END {
        return None;
    }
    let chunks = &chunks[..end.unwrap_or(chunks.len())];
    if !SIZES.contains(&chunks.len()) || !chunks.len().is_power_of_two() {
        return None;
    }
    let colours: Vec<Colour> = chunks.iter().map(read_colour).collect::<Option<_>>()?;
    let is_empty = colours.iter().all(|colour| *colour == colours[0]);
    (!is_empty).then_some(colours)
}

fn read_colour(data: &[u8; COLOUR_SIZE]) -> Option<Colour> {
    let mut colour = [0; 3];
    for (level, bytes) in colour.iter_mut().zip(data.as_chunks::<4>().0) {
        let [high, low @ ..] = *bytes;
        if low != [0; 3] && low != [high; 3] {
            return None;
        }
        *level = high;
    }
    Some(colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(colours: u8) -> Vec<u8> {
        (0..colours)
            .flat_map(|n| [n, 0, 0, 0, n, n, n, n, 0xFF, 0, 0, 0])
            .collect()
    }

    #[test]
    fn reads_palettes() {
        let colours = read(&palette(16)).unwrap();
        assert_eq!(colours.len(), 16);
        assert_eq!(colours[3], [3, 3, 0xFF]);

        let mut marked = palette(32);
        marked.extend(HUNK_END);
        assert_eq!(read(&marked).unwrap().len(), 32);
        marked.extend([9; 50]);
        assert_eq!(read(&marked).unwrap().len(), 32);
    }

    #[test]
    fn leaves_other_files() {
        assert!(read(&[]).is_none());
        assert!(read(&palette(15)).is_none());
        assert!(read(&palette(16)[1..]).is_none());
        // All black, and 256 colours of three bytes.
        assert!(read(&[0; 768]).is_none());
        let bytes: Vec<u8> = (0..768).map(|n| (n % 251) as u8).collect();
        assert!(read(&bytes).is_none());
    }
}
