//! Names for the locations that a program refers to.

use std::collections::{BTreeMap, BTreeSet};

use super::references::{HunkAddress, Reference};
use super::resolver::SymbolResolver;
use crate::hunk::types::{Hunk, HunkType};

/// A hunk as the listing prints it.
pub(crate) struct LabelledHunk<'a> {
    pub hunk: &'a Hunk,
    /// Offsets where a line starts, and so where a label can be defined.
    pub line_starts: BTreeSet<u32>,
    /// Size in memory. A label can be defined here too, after the last line.
    pub end: u32,
}

/// Every label in a listing.
///
/// Names come from the file's symbols first, then from the caller's resolver.
/// Other locations that something refers to get a generated name such as
/// `loc_001A`. A location that is not at the start of a line is written
/// relative to the line it falls in, so every label used is also defined.
pub(crate) struct Labels<'a> {
    hunks: BTreeMap<usize, NamedHunk>,
    symbols: BTreeMap<HunkAddress, Vec<&'a str>>,
    generated: BTreeSet<HunkAddress>,
    resolver: Option<&'a dyn SymbolResolver>,
}

struct NamedHunk {
    /// Start of generated names, such as `loc` or `loc_2`.
    prefix: String,
    line_starts: BTreeSet<u32>,
    end: u32,
}

impl<'a> Labels<'a> {
    pub fn new(
        hunks: Vec<LabelledHunk<'a>>,
        references: &[Reference],
        resolver: Option<&'a dyn SymbolResolver>,
    ) -> Self {
        let mut labels = Labels {
            hunks: BTreeMap::new(),
            symbols: BTreeMap::new(),
            generated: BTreeSet::new(),
            resolver,
        };

        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in &hunks {
            *kinds.entry(prefix(entry.hunk.hunk_type)).or_default() += 1;
        }
        for entry in hunks {
            let hunk = entry.hunk.index;
            let mut prefix = prefix(entry.hunk.hunk_type).to_string();
            if kinds[prefix.as_str()] > 1 {
                prefix = format!("{prefix}_{hunk}");
            }
            for symbol in &entry.hunk.symbols {
                if symbol.value <= entry.end && !symbol.name.is_empty() {
                    let offset = symbol.value;
                    let names = labels.symbols.entry(HunkAddress { hunk, offset });
                    names.or_default().push(&symbol.name);
                }
            }
            let named = NamedHunk {
                prefix,
                line_starts: entry.line_starts,
                end: entry.end,
            };
            labels.hunks.insert(hunk, named);
        }

        // Generate the names that references and mid-line symbols rely on
        let symbols: Vec<_> = labels.symbols.keys().copied().collect();
        let needed: Vec<_> = references
            .iter()
            .filter(|reference| labels.symbol_at(reference).is_none())
            .filter_map(|reference| labels.anchor(reference))
            .chain(symbols.iter().map(|&symbol| labels.line_of(symbol)))
            .filter(|anchor| !labels.symbols.contains_key(anchor))
            .collect();
        labels.generated.extend(needed);
        labels
    }

    /// The text for a reference, such as `loc_001A` or `buffer+4`.
    ///
    /// `None` if the hunk does not exist, or if the target is outside it and
    /// no relocation confirms that it is an address at all.
    pub fn reference(&self, reference: &Reference) -> Option<String> {
        if let Some(name) = self.symbol_at(reference) {
            return Some(name.to_string());
        }
        let anchor = self.anchor(reference)?;
        let name = self.names_at(anchor).into_iter().next()?;
        Some(match reference.offset - i64::from(anchor.offset) {
            0 => name,
            difference => format!("{name}{difference:+}"),
        })
    }

    /// The labels to print before the line at `address`, or at the end.
    pub fn names_at(&self, address: HunkAddress) -> Vec<String> {
        if let Some(names) = self.symbols.get(&address) {
            return names.iter().map(|name| name.to_string()).collect();
        }
        let given = self.resolver.and_then(|r| r.resolve_address(address));
        given
            .or_else(|| self.generated_name(address))
            .into_iter()
            .collect()
    }

    /// Symbols inside the line that starts at `line` and covers `len` bytes,
    /// each with its position relative to a label that is defined.
    pub fn symbols_inside(&self, line: HunkAddress, len: u32) -> Vec<(&'a str, String)> {
        let hunk = line.hunk;
        let inside = (line.offset + 1)..(line.offset + len).max(line.offset + 1);
        let range = HunkAddress {
            hunk,
            offset: inside.start,
        }..HunkAddress {
            hunk,
            offset: inside.end,
        };
        let Some(base) = self.names_at(line).into_iter().next() else {
            return Vec::new();
        };
        self.symbols
            .range(range)
            .flat_map(|(address, names)| {
                let position = format!("{base}+{}", address.offset - line.offset);
                names.iter().map(move |name| (*name, position.clone()))
            })
            .collect()
    }

    fn generated_name(&self, address: HunkAddress) -> Option<String> {
        self.generated.contains(&address).then(|| {
            let prefix = &self.hunks[&address.hunk].prefix;
            format!("{prefix}_{:04X}", address.offset)
        })
    }

    fn symbol_at(&self, reference: &Reference) -> Option<&'a str> {
        let address = HunkAddress {
            hunk: reference.hunk,
            offset: u32::try_from(reference.offset).ok()?,
        };
        self.symbols.get(&address)?.first().copied()
    }

    /// The place to define a label for a reference.
    fn anchor(&self, reference: &Reference) -> Option<HunkAddress> {
        let end = i64::from(self.hunks.get(&reference.hunk)?.end);
        if !reference.relocated && !(0..=end).contains(&reference.offset) {
            return None;
        }
        Some(self.line_of(HunkAddress {
            hunk: reference.hunk,
            offset: reference.offset.clamp(0, end) as u32,
        }))
    }

    /// The start of the line that contains an address in a known hunk.
    fn line_of(&self, address: HunkAddress) -> HunkAddress {
        let hunk = &self.hunks[&address.hunk];
        let offset = if address.offset == hunk.end {
            hunk.end
        } else {
            let start = hunk.line_starts.range(..=address.offset).next_back();
            start.copied().unwrap_or(0)
        };
        HunkAddress { offset, ..address }
    }
}

/// Generated names show what kind of hunk they are in.
fn prefix(hunk_type: HunkType) -> &'static str {
    match hunk_type {
        HunkType::Code => "loc",
        HunkType::Data => "dat",
        _ => "bss",
    }
}
