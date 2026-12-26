use super::error::HunkError;
use super::types::*;

/// A zero-copy cursor over a byte slice for big-endian binary parsing.
///
/// All Amiga hunk data is big-endian (68k native byte order) and
/// longword-aligned. The cursor tracks a read position and provides
/// checked reads that return `HunkError` on out-of-bounds access.
pub(super) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Cursor { data, pos: 0 }
    }

    pub(super) fn position(&self) -> usize {
        self.pos
    }

    /// Go back to a position from before.
    pub(super) fn rewind(&mut self, position: usize) {
        self.pos = position;
    }

    pub(super) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(super) fn read_u32_be(&mut self) -> Result<u32, HunkError> {
        if self.pos + 4 > self.data.len() {
            return Err(HunkError::TooShort {
                offset: self.pos,
                needed: 4,
                available: self.remaining(),
            });
        }
        let bytes = &self.data[self.pos..self.pos + 4];
        self.pos += 4;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(super) fn read_u16_be(&mut self) -> Result<u16, HunkError> {
        if self.pos + 2 > self.data.len() {
            return Err(HunkError::TooShort {
                offset: self.pos,
                needed: 2,
                available: self.remaining(),
            });
        }
        let bytes = &self.data[self.pos..self.pos + 2];
        self.pos += 2;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// Read `count` longwords.
    pub(super) fn read_longs(&mut self, count: u32) -> Result<Vec<u32>, HunkError> {
        let (longs, _) = self.read_bytes(longs_to_bytes(count))?.as_chunks();
        Ok(longs.iter().copied().map(u32::from_be_bytes).collect())
    }

    pub(super) fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], HunkError> {
        if n > self.remaining() {
            return Err(HunkError::TooShort {
                offset: self.pos,
                needed: n,
                available: self.remaining(),
            });
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    pub(super) fn skip(&mut self, n: usize) -> Result<(), HunkError> {
        if n > self.remaining() {
            return Err(HunkError::TooShort {
                offset: self.pos,
                needed: n,
                available: self.remaining(),
            });
        }
        self.pos += n;
        Ok(())
    }

    /// Align the cursor position up to the next longword (4-byte) boundary.
    pub(super) fn align_to_longword(&mut self) {
        let rem = self.pos % 4;
        if rem != 0 {
            let skip = 4 - rem;
            // Don't error if we're exactly at the end after alignment
            self.pos = (self.pos + skip).min(self.data.len());
        }
    }

    /// Read an Amiga-style length-prefixed string.
    ///
    /// The first longword gives the string length in longwords (4-byte units).
    /// The string data follows, null-padded to a longword boundary.
    pub(super) fn read_amiga_string(&mut self) -> Result<String, HunkError> {
        let num_longs = self.read_u32_be()?;
        self.read_name(num_longs)
    }

    /// Read a string of known length in longwords.
    pub(super) fn read_name(&mut self, num_longs: u32) -> Result<String, HunkError> {
        // Sanity check: strings shouldn't be megabytes long
        if num_longs > 0x10000 {
            return Err(HunkError::InvalidStringLength {
                length: num_longs,
                offset: self.pos - 4,
            });
        }
        let byte_len = (num_longs as usize) * 4;
        let bytes = self.read_bytes(byte_len)?;
        // Find the actual string end (first null byte or full length)
        let str_end = bytes.iter().position(|&b| b == 0).unwrap_or(byte_len);
        Ok(String::from_utf8_lossy(&bytes[..str_end]).into_owned())
    }

    pub(super) fn is_eof(&self) -> bool {
        self.pos >= self.data.len()
    }
}

/// Convert a longword count from the file to bytes.
///
/// Saturates so that a corrupt count fails the next bounds check instead of
/// wrapping on 32-bit targets such as WASM.
pub(super) fn longs_to_bytes(longs: u32) -> usize {
    (longs as usize).saturating_mul(4)
}

/// Parse a complete Amiga hunk executable from raw bytes.
///
/// For object files and link libraries, use
/// [`parse_object_file`](super::object::parse_object_file).
///
/// This is the main entry point for the hunk parser. It expects the
/// complete file contents as a byte slice and returns a structured
/// representation of all hunks, their data, relocations, and symbols.
///
/// # Example
///
/// ```no_run
/// use dis68k::hunk::parser::parse_hunk_file;
///
/// let file_data = std::fs::read("program.exe").unwrap();
/// let hunk_file = parse_hunk_file(&file_data).unwrap();
/// for hunk in &hunk_file.hunks {
///     println!("Hunk {}: {} ({} bytes)", hunk.index, hunk.hunk_type, hunk.data.len());
/// }
/// ```
pub fn parse_hunk_file(data: &[u8]) -> Result<HunkFile, HunkError> {
    let mut cursor = Cursor::new(data);

    // --- Read and validate the HUNK_HEADER ---
    let magic = cursor.read_u32_be()?;
    if magic != hunk_ids::HUNK_HEADER {
        return Err(HunkError::BadMagic { found: magic });
    }

    // Skip resident library names (sequence of strings terminated by empty string)
    loop {
        let name_len = cursor.read_u32_be()?;
        if name_len == 0 {
            break;
        }
        // Skip the string data
        cursor.skip(longs_to_bytes(name_len))?;
    }

    // Size of the loader's hunk table. This can exceed the number of hunks
    // described here, because it also covers hunks in overlays.
    let table_size = cursor.read_u32_be()?;
    if table_size > 65536 {
        return Err(HunkError::InvalidValue {
            context: "hunk count > 65536",
            value: table_size,
        });
    }

    let first_hunk = cursor.read_u32_be()?;
    let last_hunk = cursor.read_u32_be()?;
    if last_hunk < first_hunk || last_hunk - first_hunk >= 65536 {
        return Err(HunkError::InvalidValue {
            context: "last hunk number",
            value: last_hunk,
        });
    }
    let num_hunks = (last_hunk - first_hunk) as usize + 1;

    // Read the size table: one entry per hunk
    // (not preallocated: the count is untrusted)
    let mut hunk_sizes = Vec::new();
    let mut hunk_mem_types = Vec::new();
    for _ in 0..num_hunks {
        let size_word = cursor.read_u32_be()?;
        let mem_type = MemoryType::from_flags(size_word);
        let size_longs = size_word & hunk_ids::ID_MASK;
        let size_bytes = size_longs * 4;

        // If extended memory type (both bits set), read the additional spec word
        if matches!(mem_type, MemoryType::Extended(_)) {
            let _ext_attr = cursor.read_u32_be()?;
        }

        hunk_mem_types.push(mem_type);
        hunk_sizes.push(size_bytes);
    }

    // --- Parse the hunk content ---
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut warnings = Vec::new();
    // True between a content hunk and its HUNK_END
    let mut hunk_open = false;
    // A HUNK_NAME whose hunk is not known yet. It names the next content hunk,
    // unless the open hunk ends first.
    let mut pending_name: Option<String> = None;

    while !cursor.is_eof() {
        let type_word = match cursor.read_u32_be() {
            Ok(w) => w,
            Err(_) => break, // Fewer than 4 trailing bytes
        };
        let type_offset = cursor.position() - 4;

        let mem_flags = MemoryType::from_flags(type_word);
        let Some(hunk_type) = HunkType::from_raw(type_word) else {
            // Advisory hunks, and IDs newer than the ones we know, have the
            // same layout as HUNK_DEBUG so that loaders can skip them.
            let is_skippable = (type_word & hunk_ids::ADVISORY_FLAG) != 0
                || (type_word & hunk_ids::ID_MASK) > hunk_ids::HUNK_ABSRELOC16;
            if !is_skippable {
                return Err(HunkError::UnknownHunkType {
                    raw: type_word,
                    offset: type_offset,
                });
            }
            let longs = cursor.read_u32_be()?;
            cursor.skip(longs_to_bytes(longs))?;
            warnings.push(HunkWarning::SkippedUnknownHunk {
                raw: type_word,
                offset: type_offset,
            });
            continue;
        };

        // A content hunk always starts a new hunk, even if the previous one
        // has no HUNK_END. The loader accepts that and some files rely on it.
        let current_hunk_idx = hunks.len();

        match hunk_type {
            HunkType::Code | HunkType::Data => {
                let data_bytes = longs_to_bytes(cursor.read_u32_be()?);
                let content = cursor.read_bytes(data_bytes)?.to_vec();

                let alloc_size = if current_hunk_idx < hunk_sizes.len() {
                    hunk_sizes[current_hunk_idx]
                } else {
                    data_bytes as u32
                };

                let memory_type = if current_hunk_idx < hunk_mem_types.len() {
                    // Content hunk's own flags override header if non-Any
                    if matches!(mem_flags, MemoryType::Any) {
                        hunk_mem_types[current_hunk_idx]
                    } else {
                        mem_flags
                    }
                } else {
                    mem_flags
                };

                hunks.push(Hunk {
                    index: first_hunk as usize + current_hunk_idx,
                    hunk_type,
                    memory_type,
                    alloc_size,
                    data: content,
                    relocations: Vec::new(),
                    symbols: Vec::new(),
                    absolute_symbols: Vec::new(),
                    external_references: Vec::new(),
                    name: pending_name.take(),
                    debug_data: None,
                });
                hunk_open = true;
            }

            HunkType::Bss => {
                let bss_longs = cursor.read_u32_be()?;
                let alloc_size = if current_hunk_idx < hunk_sizes.len() {
                    hunk_sizes[current_hunk_idx]
                } else {
                    bss_longs.saturating_mul(4)
                };

                let memory_type = if current_hunk_idx < hunk_mem_types.len() {
                    if matches!(mem_flags, MemoryType::Any) {
                        hunk_mem_types[current_hunk_idx]
                    } else {
                        mem_flags
                    }
                } else {
                    mem_flags
                };

                hunks.push(Hunk {
                    index: first_hunk as usize + current_hunk_idx,
                    hunk_type,
                    memory_type,
                    alloc_size,
                    data: Vec::new(),
                    relocations: Vec::new(),
                    symbols: Vec::new(),
                    absolute_symbols: Vec::new(),
                    external_references: Vec::new(),
                    name: pending_name.take(),
                    debug_data: None,
                });
                hunk_open = true;
            }

            HunkType::Reloc32 => {
                parse_relocations(&mut cursor, &mut hunks, RelocationKind::Absolute, 4)?;
            }

            // In an executable, 0x3F7 is RELOC32SHORT under another number
            HunkType::Reloc32Short | HunkType::DReloc32 => {
                parse_reloc32_short(&mut cursor, &mut hunks, RelocationKind::Absolute)?;
            }

            // PC-relative relocations use the same 16-bit layout in executables
            HunkType::RelReloc32 => {
                parse_reloc32_short(&mut cursor, &mut hunks, RelocationKind::PcRelative)?;
            }

            HunkType::Symbol => {
                parse_symbols(&mut cursor, &mut hunks)?;
            }

            HunkType::Debug => {
                let debug_bytes = longs_to_bytes(cursor.read_u32_be()?);
                let debug_data = cursor.read_bytes(debug_bytes)?.to_vec();
                if let Some(hunk) = hunks.last_mut() {
                    hunk.debug_data = Some(debug_data);
                }
            }

            HunkType::End => {
                if hunk_open {
                    name_last_hunk(&mut hunks, &mut pending_name);
                }
                hunk_open = false;
                // If we've parsed all hunks, we can stop
                if hunks.len() >= num_hunks {
                    break;
                }
            }

            HunkType::Name => {
                pending_name = Some(cursor.read_amiga_string()?);
            }

            HunkType::Ext => {
                // Only a linker needs these, and it leaves none
                skip_ext_block(&mut cursor)?;
            }

            // Loaders do not know these
            HunkType::RelReloc16
            | HunkType::RelReloc8
            | HunkType::DReloc16
            | HunkType::DReloc8
            | HunkType::AbsReloc16 => {
                skip_reloc_block(&mut cursor)?;
            }

            HunkType::Overlay | HunkType::Break => {
                // Overlay executables — skip for now
                break;
            }

            HunkType::Header => {
                return Err(HunkError::InvalidValue {
                    context: "unexpected HUNK_HEADER in body",
                    value: type_word,
                });
            }

            HunkType::Unit | HunkType::Lib | HunkType::Index => {
                // Only object files and link libraries have these
                return Err(HunkError::InvalidValue {
                    context: "object/library hunk in executable",
                    value: type_word,
                });
            }
        }
    }

    // The last hunk may also lack its HUNK_END
    if hunk_open {
        name_last_hunk(&mut hunks, &mut pending_name);
    }

    if hunks.len() != num_hunks {
        return Err(HunkError::HunkCountMismatch {
            expected: num_hunks,
            found: hunks.len(),
        });
    }

    check_relocations(&hunks, first_hunk, last_hunk, &mut warnings);

    Ok(HunkFile {
        unit: None,
        hunks,
        first_hunk,
        last_hunk,
        warnings,
    })
}

/// Give the last hunk a name found inside it, unless it already has one.
pub(super) fn name_last_hunk(hunks: &mut [Hunk], pending_name: &mut Option<String>) {
    if let Some(hunk) = hunks.last_mut().filter(|hunk| hunk.name.is_none()) {
        hunk.name = pending_name.take();
    }
}

/// Report relocations that point outside their hunk or at a missing hunk.
pub(super) fn check_relocations(
    hunks: &[Hunk],
    first_hunk: u32,
    last_hunk: u32,
    warnings: &mut Vec<HunkWarning>,
) {
    for hunk in hunks {
        let mut check = |offsets: &[u32], width: u8| {
            let mut outside = offsets
                .iter()
                .filter(|&&offset| !hunk.has_field(offset, width));
            if let Some(&first_offset) = outside.next() {
                warnings.push(HunkWarning::RelocationOutOfRange {
                    hunk: hunk.index,
                    count: 1 + outside.count(),
                    first_offset,
                });
            }
        };
        for reloc in &hunk.relocations {
            check(&reloc.offsets, reloc.width);
        }
        for external in &hunk.external_references {
            check(&external.offsets, external.width);
        }
        for reloc in &hunk.relocations {
            if !(first_hunk..=last_hunk).contains(&reloc.target_hunk) {
                warnings.push(HunkWarning::RelocationTargetMissing {
                    hunk: hunk.index,
                    target_hunk: reloc.target_hunk,
                });
            }
        }
    }
}

/// Parse HUNK_RELOC32 or another block with 32-bit entries: groups of (count,
/// target_hunk, offsets...) until count == 0. `width` is the size of the
/// fields that they patch.
pub(super) fn parse_relocations(
    cursor: &mut Cursor<'_>,
    hunks: &mut [Hunk],
    kind: RelocationKind,
    width: u8,
) -> Result<(), HunkError> {
    loop {
        let count = cursor.read_u32_be()?;
        if count == 0 {
            break;
        }
        let target_hunk = cursor.read_u32_be()?;
        let offsets = cursor.read_longs(count)?;
        if let Some(hunk) = hunks.last_mut() {
            hunk.relocations.push(Relocation {
                target_hunk,
                kind,
                width,
                offsets,
            });
        }
    }
    Ok(())
}

/// Parse HUNK_RELOC32SHORT: same structure but with 16-bit values.
pub(super) fn parse_reloc32_short(
    cursor: &mut Cursor<'_>,
    hunks: &mut [Hunk],
    kind: RelocationKind,
) -> Result<(), HunkError> {
    loop {
        let count = usize::from(cursor.read_u16_be()?);
        if count == 0 {
            break;
        }
        let target_hunk = u32::from(cursor.read_u16_be()?);
        let (offsets, _) = cursor.read_bytes(count * 2)?.as_chunks();
        let offsets = offsets
            .iter()
            .map(|&bytes| u32::from(u16::from_be_bytes(bytes)))
            .collect();
        if let Some(hunk) = hunks.last_mut() {
            hunk.relocations.push(Relocation {
                target_hunk,
                kind,
                width: 4,
                offsets,
            });
        }
    }
    // RELOC32SHORT must be padded to longword boundary
    cursor.align_to_longword();
    Ok(())
}

/// Parse HUNK_SYMBOL: pairs of (name, value) until name_length == 0.
pub(super) fn parse_symbols(cursor: &mut Cursor<'_>, hunks: &mut [Hunk]) -> Result<(), HunkError> {
    loop {
        let name_longs = cursor.read_u32_be()?;
        if name_longs == 0 {
            break;
        }
        let name = cursor.read_name(name_longs)?;
        let value = cursor.read_u32_be()?;

        if let Some(hunk) = hunks.last_mut() {
            hunk.symbols.push(Symbol {
                name,
                value,
                exported: false,
            });
        }
    }
    Ok(())
}

/// Skip a HUNK_EXT block (same termination pattern as HUNK_SYMBOL but more complex entries).
fn skip_ext_block(cursor: &mut Cursor<'_>) -> Result<(), HunkError> {
    loop {
        let header = cursor.read_u32_be()?;
        if header == 0 {
            break;
        }
        let ext_type = (header >> 24) & 0xFF;
        let name_longs = header & 0x00FFFFFF;
        // Skip the name
        cursor.skip(longs_to_bytes(name_longs))?;

        if ext_type < 128 {
            // Definition: has a value longword
            cursor.skip(4)?;
        } else if ext_type == 130 || ext_type == 137 {
            // Common symbol: value + reference count + offsets
            cursor.skip(4)?; // common size
            let ref_count = cursor.read_u32_be()?;
            cursor.skip(longs_to_bytes(ref_count))?;
        } else {
            // Reference: has a count + offsets
            let ref_count = cursor.read_u32_be()?;
            cursor.skip(longs_to_bytes(ref_count))?;
        }
    }
    Ok(())
}

/// Skip a standard relocation block (same pattern as RELOC32: count/target/offsets groups).
fn skip_reloc_block(cursor: &mut Cursor<'_>) -> Result<(), HunkError> {
    loop {
        let count = cursor.read_u32_be()?;
        if count == 0 {
            break;
        }
        // target hunk + offsets
        cursor.skip(longs_to_bytes(count).saturating_add(4))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper to build a minimal valid hunk executable in memory.
    fn build_executable(hunks_data: &[HunkBuilder]) -> Vec<u8> {
        let mut out = Vec::new();

        // HUNK_HEADER
        out.extend_from_slice(&hunk_ids::HUNK_HEADER.to_be_bytes());
        // No resident library names
        out.extend_from_slice(&0u32.to_be_bytes());
        // Number of hunks
        let num_hunks = hunks_data.len() as u32;
        out.extend_from_slice(&num_hunks.to_be_bytes());
        // First/last hunk
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&(num_hunks.saturating_sub(1)).to_be_bytes());
        // Size table
        for hunk in hunks_data {
            let size_longs = (hunk.data.len() / 4) as u32;
            out.extend_from_slice(&size_longs.to_be_bytes());
        }
        // Hunk bodies
        for hunk in hunks_data {
            // Hunk type
            let type_id = match hunk.hunk_type {
                HunkType::Code => hunk_ids::HUNK_CODE,
                HunkType::Data => hunk_ids::HUNK_DATA,
                HunkType::Bss => hunk_ids::HUNK_BSS,
                _ => panic!("unsupported hunk type in test builder"),
            };
            out.extend_from_slice(&type_id.to_be_bytes());

            if hunk.hunk_type == HunkType::Bss {
                let size_longs = (hunk.data.len() / 4) as u32;
                out.extend_from_slice(&size_longs.to_be_bytes());
            } else {
                let size_longs = (hunk.data.len() / 4) as u32;
                out.extend_from_slice(&size_longs.to_be_bytes());
                out.extend_from_slice(&hunk.data);
            }

            // HUNK_END
            out.extend_from_slice(&hunk_ids::HUNK_END.to_be_bytes());
        }
        out
    }

    struct HunkBuilder {
        hunk_type: HunkType,
        data: Vec<u8>,
    }

    #[test]
    fn parse_minimal_code_hunk() {
        // A single code hunk containing just RTS (0x4E75), padded to longword
        let exe = build_executable(&[HunkBuilder {
            hunk_type: HunkType::Code,
            data: vec![0x4E, 0x75, 0x00, 0x00],
        }]);

        let result = parse_hunk_file(&exe).unwrap();
        assert_eq!(result.hunks.len(), 1);
        assert_eq!(result.hunks[0].hunk_type, HunkType::Code);
        assert_eq!(result.hunks[0].data, vec![0x4E, 0x75, 0x00, 0x00]);
        assert_eq!(result.hunks[0].alloc_size, 4);
        assert_eq!(result.first_hunk, 0);
        assert_eq!(result.last_hunk, 0);
    }

    #[test]
    fn parse_code_and_data_hunks() {
        let exe = build_executable(&[
            HunkBuilder {
                hunk_type: HunkType::Code,
                data: vec![0x4E, 0x75, 0x00, 0x00],
            },
            HunkBuilder {
                hunk_type: HunkType::Data,
                data: vec![0x00, 0x00, 0x00, 0x42],
            },
        ]);

        let result = parse_hunk_file(&exe).unwrap();
        assert_eq!(result.hunks.len(), 2);
        assert_eq!(result.hunks[0].hunk_type, HunkType::Code);
        assert_eq!(result.hunks[1].hunk_type, HunkType::Data);
        assert_eq!(result.hunks[1].data, vec![0x00, 0x00, 0x00, 0x42]);
    }

    #[test]
    fn parse_bss_hunk() {
        let exe = build_executable(&[HunkBuilder {
            hunk_type: HunkType::Bss,
            data: vec![0; 256], // 256 bytes = 64 longwords of BSS
        }]);

        let result = parse_hunk_file(&exe).unwrap();
        assert_eq!(result.hunks.len(), 1);
        assert_eq!(result.hunks[0].hunk_type, HunkType::Bss);
        assert!(result.hunks[0].data.is_empty()); // BSS has no content data
        assert_eq!(result.hunks[0].alloc_size, 256);
    }

    #[test]
    fn parse_reloc32() {
        // Build a code hunk with HUNK_RELOC32 manually
        let mut out = Vec::new();

        // Header
        out.extend_from_slice(&hunk_ids::HUNK_HEADER.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes()); // no lib names
        out.extend_from_slice(&1u32.to_be_bytes()); // 1 hunk
        out.extend_from_slice(&0u32.to_be_bytes()); // first
        out.extend_from_slice(&0u32.to_be_bytes()); // last
        out.extend_from_slice(&2u32.to_be_bytes()); // size: 2 longs = 8 bytes

        // HUNK_CODE
        out.extend_from_slice(&hunk_ids::HUNK_CODE.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes()); // 2 longs of code
        out.extend_from_slice(&[0x4E, 0xB9, 0x00, 0x00, 0x00, 0x00, 0x4E, 0x75]);

        // HUNK_RELOC32
        out.extend_from_slice(&hunk_ids::HUNK_RELOC32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes()); // 1 offset
        out.extend_from_slice(&0u32.to_be_bytes()); // target hunk 0
        out.extend_from_slice(&2u32.to_be_bytes()); // offset 2 (the address in JSR)
        out.extend_from_slice(&0u32.to_be_bytes()); // end of relocs

        // HUNK_END
        out.extend_from_slice(&hunk_ids::HUNK_END.to_be_bytes());

        let result = parse_hunk_file(&out).unwrap();
        assert_eq!(result.hunks[0].relocations.len(), 1);
        assert_eq!(result.hunks[0].relocations[0].target_hunk, 0);
        assert_eq!(result.hunks[0].relocations[0].offsets, vec![2]);
    }

    #[test]
    fn parse_symbols() {
        let mut out = Vec::new();

        // Header
        out.extend_from_slice(&hunk_ids::HUNK_HEADER.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes()); // 1 longword = 4 bytes

        // HUNK_CODE
        out.extend_from_slice(&hunk_ids::HUNK_CODE.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&[0x4E, 0x75, 0x00, 0x00]); // RTS + pad

        // HUNK_SYMBOL
        out.extend_from_slice(&hunk_ids::HUNK_SYMBOL.to_be_bytes());
        // Symbol: "_main" (5 chars -> 2 longwords, null-padded)
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(b"_mai");
        out.extend_from_slice(b"n\x00\x00\x00");
        out.extend_from_slice(&0u32.to_be_bytes()); // value = 0
                                                    // End of symbols
        out.extend_from_slice(&0u32.to_be_bytes());

        // HUNK_END
        out.extend_from_slice(&hunk_ids::HUNK_END.to_be_bytes());

        let result = parse_hunk_file(&out).unwrap();
        assert_eq!(result.hunks[0].symbols.len(), 1);
        assert_eq!(result.hunks[0].symbols[0].name, "_main");
        assert_eq!(result.hunks[0].symbols[0].value, 0);
    }

    #[test]
    fn error_on_bad_magic() {
        let data = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let result = parse_hunk_file(&data);
        assert!(matches!(result, Err(HunkError::BadMagic { found: 0 })));
    }

    #[test]
    fn error_on_truncated_header() {
        let data = [0x00, 0x00, 0x03, 0xF3]; // Just the magic, nothing else
        let result = parse_hunk_file(&data);
        assert!(result.is_err());
    }

    #[test]
    fn error_on_too_many_hunks() {
        let mut out = Vec::new();
        // Header
        out.extend_from_slice(&hunk_ids::HUNK_HEADER.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes()); // no lib names

        // Number of hunks - 70000 (exceeds 65536 limit)
        out.extend_from_slice(&70000u32.to_be_bytes());

        let result = parse_hunk_file(&out);
        assert!(matches!(
            result,
            Err(HunkError::InvalidValue {
                context: "hunk count > 65536",
                ..
            })
        ));
    }

    #[test]
    fn error_on_huge_reloc_count() {
        let mut out = Vec::new();

        // Header
        out.extend_from_slice(&hunk_ids::HUNK_HEADER.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes()); // size: 1 long

        // HUNK_CODE
        out.extend_from_slice(&hunk_ids::HUNK_CODE.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes()); // 1 long of code
        out.extend_from_slice(&[0x4E, 0x75, 0x00, 0x00]); // RTS

        // HUNK_RELOC32 with huge count
        out.extend_from_slice(&hunk_ids::HUNK_RELOC32.to_be_bytes());
        out.extend_from_slice(&0x100000u32.to_be_bytes()); // Huge count
                                                           // We stop here. The file is now too short to contain 0x100000 * 4 bytes.

        let result = parse_hunk_file(&out);
        // Should fail with TooShort, NOT panic with OOM
        assert!(matches!(result, Err(HunkError::TooShort { .. })));
    }

    /// Build a file from longwords: a header for `sizes`, then `body`.
    fn file(sizes: &[u32], body: &[u32]) -> Vec<u8> {
        let count = sizes.len() as u32;
        let header = [hunk_ids::HUNK_HEADER, 0, count, 0, count - 1];
        header
            .iter()
            .chain(sizes)
            .chain(body)
            .flat_map(|word| word.to_be_bytes())
            .collect()
    }

    const CODE: u32 = hunk_ids::HUNK_CODE;
    const DATA: u32 = hunk_ids::HUNK_DATA;
    const END: u32 = hunk_ids::HUNK_END;
    const RTS_RTS: u32 = 0x4E75_4E75;

    #[test]
    fn memory_flags() {
        let body = [
            CODE, 1, RTS_RTS, END, CODE, 1, RTS_RTS, END, CODE, 1, RTS_RTS, END,
        ];
        let result = parse_hunk_file(&file(&[0x4000_0001, 0x8000_0001, 1], &body)).unwrap();
        let types: Vec<_> = result.hunks.iter().map(|h| h.memory_type).collect();
        assert_eq!(types, [MemoryType::Chip, MemoryType::Fast, MemoryType::Any]);
    }

    #[test]
    fn relocations_far_outside_the_hunk() {
        // 0xFFFFFFFE plus the width does not fit in 32 bits
        let body = [
            CODE,
            2,
            0,
            0,
            hunk_ids::HUNK_RELOC32,
            2,
            0,
            4,
            0xFFFF_FFFE,
            0,
            END,
        ];
        let result = parse_hunk_file(&file(&[2], &body)).unwrap();
        let expected = HunkWarning::RelocationOutOfRange {
            hunk: 0,
            count: 1,
            first_offset: 0xFFFF_FFFE,
        };
        assert_eq!(result.warnings, [expected]);
        let hunk = &result.hunks[0];
        assert!(hunk.has_field(4, 4) && !hunk.has_field(5, 4));
        assert!(hunk.has_field(7, 1) && !hunk.has_field(8, 1));
    }

    #[test]
    fn short_relocations_under_every_id() {
        // One offset (2) into hunk 0, end marker, padding
        let relocs = [0x0001_0000, 0x0002_0000];
        for (id, kind) in [
            (hunk_ids::HUNK_RELOC32SHORT, RelocationKind::Absolute),
            (hunk_ids::HUNK_DREL32, RelocationKind::Absolute),
            (hunk_ids::HUNK_RELRELOC32, RelocationKind::PcRelative),
        ] {
            let body = [
                CODE,
                2,
                0x4EB9_0000,
                0x0000_4E75,
                id,
                relocs[0],
                relocs[1],
                END,
            ];
            let result = parse_hunk_file(&file(&[2], &body)).unwrap();
            let expected = Relocation {
                target_hunk: 0,
                kind,
                width: 4,
                offsets: vec![2],
            };
            assert_eq!(result.hunks[0].relocations, [expected], "id {id:X}");
            assert!(result.warnings.is_empty());
        }
    }

    #[test]
    fn missing_hunk_end() {
        let body = [CODE, 1, RTS_RTS, DATA, 1, 5, END];
        let result = parse_hunk_file(&file(&[1, 3], &body)).unwrap();
        assert_eq!(result.hunks.len(), 2);
        assert_eq!(result.hunks[1].index, 1);
        assert_eq!(result.hunks[1].alloc_size, 12);
    }

    #[test]
    fn hunk_names() {
        const NAME: u32 = hunk_ids::HUNK_NAME;
        let (text, data) = (u32::from_be_bytes(*b"text"), u32::from_be_bytes(*b"data"));

        let body = [
            NAME, 1, text, CODE, 1, RTS_RTS, END, NAME, 1, data, DATA, 1, 5, END,
        ];
        let result = parse_hunk_file(&file(&[1, 1], &body)).unwrap();
        assert_eq!(result.hunks[0].name.as_deref(), Some("text"));
        assert_eq!(result.hunks[1].name.as_deref(), Some("data"));

        // Inside its hunk, with and without HUNK_END
        let body = [CODE, 1, RTS_RTS, NAME, 1, text, END];
        for body in [&body[..], &body[..6]] {
            let result = parse_hunk_file(&file(&[1], body)).unwrap();
            assert_eq!(result.hunks[0].name.as_deref(), Some("text"));
        }

        // Without HUNK_END, a name before the next hunk belongs to that hunk
        let body = [CODE, 1, RTS_RTS, NAME, 1, data, DATA, 1, 5, END];
        let result = parse_hunk_file(&file(&[1, 1], &body)).unwrap();
        assert_eq!(result.hunks[0].name, None);
        assert_eq!(result.hunks[1].name.as_deref(), Some("data"));
    }

    #[test]
    fn unknown_hunk_types() {
        // A known type with the advisory flag is handled normally
        let debug = hunk_ids::HUNK_DEBUG | hunk_ids::ADVISORY_FLAG;
        let body = [CODE, 1, RTS_RTS, debug, 1, 0x1234, END];
        let result = parse_hunk_file(&file(&[1], &body)).unwrap();
        assert_eq!(
            result.hunks[0].debug_data.as_deref(),
            Some(&[0, 0, 0x12, 0x34][..])
        );
        assert!(result.warnings.is_empty());

        // Unknown types are skipped if flagged, or newer than the known range
        for raw in [0x2000_0123, 0x0000_0408] {
            let body = [CODE, 1, RTS_RTS, raw, 1, 0x1234, END];
            let result = parse_hunk_file(&file(&[1], &body)).unwrap();
            let expected = HunkWarning::SkippedUnknownHunk { raw, offset: 36 };
            assert_eq!(result.warnings, [expected]);
        }

        // Anything else means we have lost our place in the file
        let body = [CODE, 1, RTS_RTS, 0x123, 1, 0x1234, END];
        let result = parse_hunk_file(&file(&[1], &body));
        assert!(matches!(
            result,
            Err(HunkError::UnknownHunkType { raw: 0x123, .. })
        ));
    }

    #[test]
    fn size_table_covers_first_to_last_hunk() {
        // An overlay file reserves 5 table slots but its root has one hunk
        let words = [hunk_ids::HUNK_HEADER, 0, 5, 0, 0, 1, CODE, 1, RTS_RTS, END];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        assert_eq!(parse_hunk_file(&bytes).unwrap().hunks.len(), 1);

        let words = [hunk_ids::HUNK_HEADER, 0, 1, 1, 0];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        assert!(matches!(
            parse_hunk_file(&bytes),
            Err(HunkError::InvalidValue { .. })
        ));
    }

    #[test]
    fn suspicious_relocations_are_reported() {
        const RELOC32: u32 = hunk_ids::HUNK_RELOC32;
        // Offsets 0 (fine), 2 and 0x1000 (outside a 4-byte hunk), into hunk 9
        let body = [CODE, 1, RTS_RTS, RELOC32, 3, 9, 0, 2, 0x1000, 0, END];
        let result = parse_hunk_file(&file(&[1], &body)).unwrap();
        assert_eq!(
            result.warnings,
            [
                HunkWarning::RelocationOutOfRange {
                    hunk: 0,
                    count: 2,
                    first_offset: 2
                },
                HunkWarning::RelocationTargetMissing {
                    hunk: 0,
                    target_hunk: 9
                },
            ]
        );
    }
}
