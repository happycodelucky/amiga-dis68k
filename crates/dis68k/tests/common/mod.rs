//! Builds hunk files for tests.

// Each test file uses only some of this
#![allow(dead_code)]

pub const CODE: u32 = 0x3E9;
pub const DATA: u32 = 0x3EA;
pub const BSS: u32 = 0x3EB;

#[derive(Clone, Default)]
pub struct TestHunk<'a> {
    pub kind: u32,
    /// Size in longwords, if it differs from the contents
    pub alloc: Option<u32>,
    pub bytes: Vec<u8>,
    /// (target hunk, offset of the longword)
    pub relocations: &'a [(u32, u32)],
    /// The same, for relocations relative to the longword (HUNK_RELRELOC32)
    pub pc_relative: &'a [(u32, u32)],
    /// Names of exactly four letters
    pub symbols: &'a [(&'a [u8; 4], u32)],
}

pub fn code(words: &[u16]) -> TestHunk<'static> {
    contents(CODE, words.iter().flat_map(|w| w.to_be_bytes()).collect())
}

pub fn data(bytes: &[u8]) -> TestHunk<'static> {
    contents(DATA, bytes.to_vec())
}

pub fn contents(kind: u32, bytes: Vec<u8>) -> TestHunk<'static> {
    assert_eq!(bytes.len() % 4, 0, "contents must fill whole longwords");
    TestHunk {
        kind,
        bytes,
        ..Default::default()
    }
}

pub fn build(hunks: &[TestHunk<'_>]) -> Vec<u8> {
    let count = hunks.len() as u32;
    let mut out: Vec<u8> = Vec::new();
    let put = |out: &mut Vec<u8>, longs: &[u32]| {
        out.extend(longs.iter().flat_map(|long| long.to_be_bytes()));
    };
    put(&mut out, &[0x3F3, 0, count, 0, count - 1]);
    for hunk in hunks {
        let stored = hunk.bytes.len() as u32 / 4;
        put(&mut out, &[hunk.alloc.unwrap_or(stored)]);
    }
    for hunk in hunks {
        if hunk.kind == BSS {
            put(&mut out, &[BSS, hunk.alloc.unwrap()]);
        } else {
            put(&mut out, &[hunk.kind, hunk.bytes.len() as u32 / 4]);
            out.extend(&hunk.bytes);
        }
        if !hunk.relocations.is_empty() {
            put(&mut out, &[0x3EC]);
            for &(target, offset) in hunk.relocations {
                put(&mut out, &[1, target, offset]);
            }
            put(&mut out, &[0]);
        }
        if !hunk.pc_relative.is_empty() {
            put(&mut out, &[0x3FD]);
            for &(target, offset) in hunk.pc_relative {
                out.extend(
                    [1, target as u16, offset as u16]
                        .map(u16::to_be_bytes)
                        .concat(),
                );
            }
            out.extend([0, 0]);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        if !hunk.symbols.is_empty() {
            put(&mut out, &[0x3F0]);
            for (name, value) in hunk.symbols {
                put(&mut out, &[1, u32::from_be_bytes(**name), *value]);
            }
            put(&mut out, &[0]);
        }
        put(&mut out, &[0x3F2]);
    }
    out
}
