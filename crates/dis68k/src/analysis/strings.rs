//! Finds text in a hunk.

use std::collections::BTreeMap;

/// The fewest visible characters that count as text.
const SHORTEST: usize = 4;

/// Finds zero-terminated strings, without reading any part of the hunk twice.
pub(crate) struct StringFinder<'a> {
    data: &'a [u8],
    /// Stretches of text that have been measured: start and end.
    runs: BTreeMap<usize, usize>,
}

impl<'a> StringFinder<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        StringFinder {
            data,
            runs: BTreeMap::new(),
        }
    }

    /// The offset of the zero that ends a string starting at `offset`.
    ///
    /// Four of its first eight characters must be visible, so that a few
    /// small numbers in a row do not count.
    pub fn find(&mut self, offset: usize) -> Option<usize> {
        let first = &self.data[offset..self.data.len().min(offset + 2 * SHORTEST)];
        let text = first.iter().take_while(|&&byte| is_text(byte));
        if text.filter(|&&byte| is_visible(byte)).count() < SHORTEST {
            return None;
        }
        let end = self.end_of_text(offset);
        (self.data.get(end) == Some(&0)).then_some(end)
    }

    fn end_of_text(&mut self, offset: usize) -> usize {
        if let Some((_, &end)) = self.runs.range(..=offset).next_back() {
            if offset < end {
                return end;
            }
        }
        // Stop at text that has already been measured
        let known = self.runs.range(offset..).next().map(|(&s, &e)| (s, e));
        let limit = known.map_or(self.data.len(), |(start, _)| start);
        let length = self.data[offset..limit]
            .iter()
            .position(|&byte| !is_text(byte));
        let end = match (length, known) {
            (Some(length), _) => offset + length,
            (None, Some((_, end))) => end,
            (None, None) => limit,
        };
        self.runs.insert(offset, end);
        end
    }
}

fn is_visible(byte: u8) -> bool {
    byte.is_ascii_graphic() || byte == b' '
}

/// Visible characters, and the control characters found in console text:
/// tab, newline, return, form feed, and the two codes that start a colour or
/// cursor command (`ESC [` and the single byte `$9B`).
fn is_text(byte: u8) -> bool {
    is_visible(byte) || matches!(byte, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B | 0x9B)
}

/// Write text as operands for `dc.b`: quoted strings and character codes.
///
/// Assemblers disagree about quotes and backslashes inside a string, so those
/// are written as codes too.
pub(crate) fn quote(text: &[u8]) -> Vec<String> {
    let quotable = |byte: u8| is_visible(byte) && byte != b'"' && byte != b'\\';
    let mut parts = Vec::new();
    for group in text.chunk_by(|&a, &b| quotable(a) && quotable(b)) {
        parts.push(match group {
            &[byte] if !quotable(byte) => match byte {
                0x1B | 0x9B => format!("${byte:02X}"),
                _ => byte.to_string(),
            },
            _ => format!("\"{}\"", String::from_utf8_lossy(group)),
        });
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_strings() {
        let find = |data: &[u8], offset| StringFinder::new(data).find(offset);
        assert_eq!(find(b"dos.library\0", 0), Some(11));
        assert_eq!(find(b"dos.library\0", 8), None); // "ary" is too short
        assert_eq!(find(b"dos.library", 0), None); // no terminator
        assert_eq!(find(b"dos\x80library\0", 0), None);
        assert_eq!(find(b"\x1B[1mBold\n\0", 0), Some(9));
        assert_eq!(find(b"\n\n\n\n\0", 0), None);
        assert_eq!(find(b"", 0), None);
    }

    #[test]
    fn measures_text_once() {
        let mut finder = StringFinder::new(b"one two three\0four");
        assert_eq!(finder.find(4), Some(13));
        assert_eq!(finder.find(8), Some(13));
        assert_eq!(finder.find(0), Some(13));
        assert_eq!(finder.find(14), None);
        assert_eq!(finder.runs.len(), 3);
    }

    #[test]
    fn quotes_text() {
        assert_eq!(quote(b"plain").join(","), r#""plain""#);
        assert_eq!(quote(b"say \"a\"\n").join(","), r#""say ",34,"a",34,10"#);
        assert_eq!(
            quote(b"\x1B[0mRAM:\\x").join(","),
            r#"$1B,"[0mRAM:",92,"x""#
        );
        assert!(quote(b"").is_empty());
    }
}
