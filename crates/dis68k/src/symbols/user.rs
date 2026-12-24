//! Addresses, ranges and symbols as people write them.

use std::fmt;
use std::str::FromStr;

use super::references::HunkAddress;

/// Why an address, a range or a symbol could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserInputError {
    /// Not a hunk number and an offset.
    Address(String),
    /// Not a hunk number and two offsets.
    Range(String),
    /// The end of a range is not after its start.
    EmptyRange(String),
    /// A line of a symbol file has no name, or something after the name.
    Symbol { line: usize },
    /// A line of a symbol file starts with something other than an address.
    SymbolAddress { line: usize, address: String },
}

impl fmt::Display for UserInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UserInputError::Address(text) => write!(
                f,
                "'{text}' is not an address; use a hexadecimal offset such as 1A4, or 2:1A4 for hunk 2"
            ),
            UserInputError::Range(text) => write!(
                f,
                "'{text}' is not a range; use hexadecimal offsets such as 100-1A4, or 2:100-1A4 for hunk 2"
            ),
            UserInputError::EmptyRange(text) => {
                write!(f, "the range '{text}' ends before it begins")
            }
            UserInputError::Symbol { line } => {
                write!(f, "line {line}: expected an address and a name")
            }
            UserInputError::SymbolAddress { line, address } => {
                let error = UserInputError::Address(address.clone());
                write!(f, "line {line}: {error}")
            }
        }
    }
}

impl std::error::Error for UserInputError {}

/// Part of a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HunkRange {
    /// The loader's hunk number, as in [`Hunk::index`](crate::Hunk::index).
    pub hunk: usize,
    pub start: u32,
    /// The offset after the last byte. `u32::MAX` means the end of the hunk.
    pub end: u32,
}

impl HunkRange {
    /// Whether any of the `len` bytes at `offset` is in the range. If there
    /// are none, whether the offset is.
    pub(crate) fn overlaps(&self, hunk: usize, offset: u32, len: u32) -> bool {
        let last = offset.saturating_add(len.saturating_sub(1));
        hunk == self.hunk && offset < self.end && last >= self.start
    }
}

/// Reads `BE44` or `1:BE44`: an optional hunk number in decimal, which is 0 if
/// left out, and an offset in hexadecimal. `$` or `0x` may precede the offset.
impl FromStr for HunkAddress {
    type Err = UserInputError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let read = || {
            let (hunk, offset) = split_hunk(text)?;
            let offset = read_hex(offset)?;
            Some(HunkAddress { hunk, offset })
        };
        read().ok_or_else(|| UserInputError::Address(text.to_string()))
    }
}

/// Reads `100-1A4` or `1:100-1A4`: the same as for an address, but with a
/// start and an end. The end is not part of the range. Without a start or an
/// end, the range reaches that end of the hunk.
impl FromStr for HunkRange {
    type Err = UserInputError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let read = || {
            let (hunk, offsets) = split_hunk(text)?;
            let (start, end) = offsets.split_once('-')?;
            let or = |text: &str, default| match text {
                "" => Some(default),
                _ => read_hex(text),
            };
            Some(HunkRange {
                hunk,
                start: or(start, 0)?,
                end: or(end, u32::MAX)?,
            })
        };
        let range = read().ok_or_else(|| UserInputError::Range(text.to_string()))?;
        if range.end <= range.start {
            return Err(UserInputError::EmptyRange(text.to_string()));
        }
        Ok(range)
    }
}

/// Read a symbol file: an address and a name on each line.
///
/// `;` and `#` start a comment. Each symbol comes with its line number.
///
/// ```
/// let symbols = dis68k::parse_symbols("001A main ; hunk 0\n1:0040 buffer").unwrap();
/// assert_eq!(symbols[1].name, "buffer");
/// assert_eq!(symbols[1].address.hunk, 1);
/// ```
pub fn parse_symbols(text: &str) -> Result<Vec<UserSymbol>, UserInputError> {
    let mut symbols = Vec::new();
    for (index, content) in text.lines().enumerate() {
        let line = index + 1;
        let content = content.split([';', '#']).next().unwrap_or("");
        let mut words = content.split_whitespace();
        let Some(address) = words.next() else {
            continue;
        };
        let address = address.parse().map_err(|_| UserInputError::SymbolAddress {
            line,
            address: address.to_string(),
        })?;
        let (Some(name), None) = (words.next(), words.next()) else {
            return Err(UserInputError::Symbol { line });
        };
        symbols.push(UserSymbol {
            address,
            name: name.to_string(),
            line,
        });
    }
    Ok(symbols)
}

/// A name that the user gives to a location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSymbol {
    pub address: HunkAddress,
    pub name: String,
    /// Where it is in the symbol file, counting from 1.
    pub line: usize,
}

fn split_hunk(text: &str) -> Option<(usize, &str)> {
    let Some((hunk, rest)) = text.split_once(':') else {
        return Some((0, text));
    };
    // `parse` would accept a sign
    let digits = hunk.bytes().all(|byte| byte.is_ascii_digit());
    Some((hunk.parse().ok().filter(|_| digits)?, rest))
}

fn read_hex(text: &str) -> Option<u32> {
    let digits = ["$", "0x", "0X"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    let valid = digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    u32::from_str_radix(digits, 16).ok().filter(|_| valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let at = |hunk, offset| Ok(HunkAddress { hunk, offset });
        assert_eq!("BE44".parse(), at(0, 0xBE44));
        assert_eq!("12:$1a".parse(), at(12, 0x1A));
        assert_eq!("1:0x1A".parse(), at(1, 0x1A));
        for text in [
            "",
            "1:",
            ":10",
            "+10",
            "1:+10",
            "-1:10",
            "+1:10",
            "xyz",
            "100000000",
            "1:2:3",
        ] {
            let error = UserInputError::Address(text.to_string());
            assert_eq!(text.parse::<HunkAddress>(), Err(error));
        }
    }

    #[test]
    fn ranges() {
        let range = |hunk, start, end| Ok(HunkRange { hunk, start, end });
        assert_eq!("100-1A4".parse(), range(0, 0x100, 0x1A4));
        assert_eq!("2:$100-0x1A4".parse(), range(2, 0x100, 0x1A4));
        assert_eq!("1:-20".parse(), range(1, 0, 0x20));
        assert_eq!("1:20-".parse(), range(1, 0x20, u32::MAX));
        assert_eq!("1:-".parse(), range(1, 0, u32::MAX));
        for text in ["", "100", "1:", "1-2-3", "x-y"] {
            let error = UserInputError::Range(text.to_string());
            assert_eq!(text.parse::<HunkRange>(), Err(error));
        }
        for text in ["20-10", "10-10"] {
            let error = UserInputError::EmptyRange(text.to_string());
            assert_eq!(text.parse::<HunkRange>(), Err(error));
        }
    }

    #[test]
    fn overlapping_ranges() {
        let range: HunkRange = "1:10-20".parse().unwrap();
        assert!(range.overlaps(1, 0x0E, 4));
        assert!(!range.overlaps(1, 0x0E, 2));
        assert!(range.overlaps(1, 0x1E, 4));
        assert!(!range.overlaps(1, 0x20, 4));
        assert!(!range.overlaps(0, 0x10, 4));
        assert!(range.overlaps(1, 0x10, 0));
        assert!(!range.overlaps(1, 0x20, 0));
    }

    #[test]
    fn symbol_files() {
        let text = "; names\n\n0010 main\r\n 1:$20\tbuffer # a comment\n";
        let symbols = parse_symbols(text).unwrap();
        let found: Vec<_> = symbols
            .iter()
            .map(|s| (s.address.hunk, s.address.offset, s.name.as_str(), s.line))
            .collect();
        assert_eq!(found, [(0, 0x10, "main", 3), (1, 0x20, "buffer", 4)]);

        let error = |text| parse_symbols(text).unwrap_err().to_string();
        assert_eq!(error("10"), "line 1: expected an address and a name");
        assert_eq!(error("\n10 a b"), "line 2: expected an address and a name");
        assert!(error("main 10").starts_with("line 1: 'main' is not an address"));
    }
}
