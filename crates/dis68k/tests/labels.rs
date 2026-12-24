//! Labels in listings: which references get one, and where it is defined.

use dis68k::{
    generate_listing, parse_hunk_file, CpuVariant, HunkAddress, ListingOptions, SymbolResolver,
};
use std::collections::BTreeSet;

const CODE: u32 = 0x3E9;
const DATA: u32 = 0x3EA;
const BSS: u32 = 0x3EB;

#[derive(Clone, Default)]
struct TestHunk<'a> {
    kind: u32,
    /// Size in longwords, if it differs from the contents
    alloc: Option<u32>,
    bytes: Vec<u8>,
    /// (target hunk, offset of the longword)
    relocations: &'a [(u32, u32)],
    /// The same, for relocations relative to the longword (HUNK_RELRELOC32)
    pc_relative: &'a [(u32, u32)],
    /// Names of exactly four letters
    symbols: &'a [(&'a [u8; 4], u32)],
}

fn code(words: &[u16]) -> TestHunk<'static> {
    contents(CODE, words.iter().flat_map(|w| w.to_be_bytes()).collect())
}

fn data(bytes: &[u8]) -> TestHunk<'static> {
    contents(DATA, bytes.to_vec())
}

fn contents(kind: u32, bytes: Vec<u8>) -> TestHunk<'static> {
    assert_eq!(bytes.len() % 4, 0, "contents must fill whole longwords");
    TestHunk {
        kind,
        bytes,
        ..Default::default()
    }
}

fn build(hunks: &[TestHunk<'_>]) -> Vec<u8> {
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

/// The contents of a listing, one string per line, without comments, headers
/// or addresses, and with runs of spaces removed.
fn lines_with(hunks: &[TestHunk<'_>], resolver: Option<&dyn SymbolResolver>) -> Vec<String> {
    let file = parse_hunk_file(&build(hunks)).unwrap();
    let options = ListingOptions {
        show_hex: false,
        show_addresses: false,
        show_line_numbers: false,
        cpu: CpuVariant::M68020,
        ..Default::default()
    };
    generate_listing(&file, &options, resolver)
        .iter()
        .map(|line| line.text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty() && !text.starts_with(';'))
        .collect()
}

fn lines(hunks: &[TestHunk<'_>]) -> Vec<String> {
    let lines = lines_with(hunks, None);
    assert_all_defined_once(&lines);
    lines
}

/// Generated names in a piece of text, such as `loc_001A`.
fn generated_names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| ["loc_", "dat_", "bss_"].iter().any(|p| word.starts_with(p)))
}

fn assert_all_defined_once(lines: &[String]) {
    let mut defined = BTreeSet::new();
    let mut used = BTreeSet::new();
    for line in lines {
        if let Some(name) = line.strip_suffix(':') {
            assert!(defined.insert(name), "{name} is defined twice");
        } else {
            used.extend(generated_names(line));
        }
    }
    let missing: Vec<_> = used.difference(&defined).collect();
    assert!(missing.is_empty(), "{missing:?} not defined in {lines:#?}");
}

#[test]
fn only_relocated_addresses_get_labels() {
    let words = [
        0x4EB9, 0x0000, 0x0004, // 00 jsr     sub (relocated)
        0x4EB9, 0x0000, 0x0004, // 06 jsr     $4.l
        0x33C0, 0x00DF, 0xF096, // 0C move.w  d0,$DFF096
        0x207C, 0x0000, 0x0002, // 12 movea.l #data+2,a0 (relocated)
        0x23FC, 0x0000, 0x0000, 0x0000, 0x0008, // 18 move.l #data,bss+8
        0x4E71, //                 22 nop
    ];
    let first = TestHunk {
        relocations: &[(1, 2), (2, 0x14), (2, 0x1A), (3, 0x1E)],
        ..code(&words)
    };
    let bss = TestHunk {
        kind: BSS,
        alloc: Some(4),
        ..Default::default()
    };
    let hunks = [
        first,
        code(&[0x4E71, 0x4E71, 0x4E75, 0x4E71]),
        data(&[1, 2, 3, 4]),
        bss,
    ];
    assert_eq!(
        lines(&hunks),
        [
            "jsr loc_1_0004",
            "jsr $00000004",
            "move.w d0,$00DFF096",
            "movea.l #dat_0002,a0",
            "move.l #dat_0000,bss_0008",
            "nop",
            "nop",
            "nop",
            "loc_1_0004:",
            "rts",
            "nop",
            "dat_0000:",
            "dc.b $01",
            "dc.b $02",
            "dat_0002:",
            "dc.b $03",
            "dc.b $04",
            "ds.b 8",
            "bss_0008:",
            "ds.b 8",
        ]
    );
}

#[test]
fn pc_relative_operands_count_from_their_extension_word() {
    // The immediate comes first, so the PC is 6 bytes past the opcode:
    // cmpi.l #1,(end,pc) at 0 has its displacement word at 6
    let words = [
        0x0CBA, 0x0000, 0x0001, 0x0010, // 00 cmpi.l  #1,(end,pc)
        0x41FA, 0x000C, //                 08 lea     (end,pc),a0
        0x303B, 0x0008, //                 0C move.w  (end,pc,d0.w),d0
        0x60FF, 0x0000, 0x0004, //         10 bra.l   end
        0x4E75, //                         16 end: rts
    ];
    assert_eq!(
        lines(&[code(&words)]),
        [
            "cmpi.l #$01,(loc_0016,pc)",
            "lea.l (loc_0016,pc),a0",
            "move.w (loc_0016,pc,d0.w),d0",
            "bra loc_0016",
            "loc_0016:",
            "rts",
        ]
    );
}

#[test]
fn full_format_operands() {
    let words = [
        0x41FB, 0x0170, 0x0000, 0x000E, //  00 lea (end.l,pc),a0
        0x43F0, 0x0170, 0x0000, 0x0002, //  08 lea (data+2,a0),a1 (relocated)
        0x4E75, 0x4E71, //                  10 end: rts, nop
    ];
    let first = TestHunk {
        relocations: &[(1, 0x0C)],
        ..code(&words)
    };
    assert_eq!(
        lines(&[first, data(&[0, 0, 0, 0])]),
        [
            "lea.l (loc_0010,pc),a0",
            "lea.l (dat_0002,a0),a1",
            "loc_0010:",
            "rts",
            "nop",
            "dc.b $00",
            "dc.b $00",
            "dat_0002:",
            "dc.b $00",
            "dc.b $00",
        ]
    );
}

#[test]
fn pc_relative_relocations_name_the_target_hunk() {
    let words = [
        0x61FF, 0x0000, 0x0004, //          00 bsr.l sub
        0x41FB, 0x0170, 0x0000, 0x0006, //  06 lea   (sub.l,pc),a0
        0x60FF, 0x0000, 0x0004, //          0E bra.l end, without a relocation
        0x4E75, 0x4E71, //                  14 end: rts, nop
    ];
    // In the lea, the PC is 2 bytes before the relocated longword, so the
    // assembler has added 2 to the target
    let first = TestHunk {
        pc_relative: &[(1, 2), (1, 0x0A)],
        ..code(&words)
    };
    let table = TestHunk {
        pc_relative: &[(1, 4)],
        ..data(&[0, 0, 0, 0, 0, 0, 0, 4])
    };
    let hunks = [first, code(&[0x4E71, 0x4E71, 0x4E75, 0x4E71]), table];
    assert_eq!(
        lines(&hunks),
        [
            "bsr loc_1_0004",
            "lea.l (loc_1_0004,pc),a0",
            "bra loc_0_0014",
            "loc_0_0014:",
            "rts",
            "nop",
            "nop",
            "nop",
            "loc_1_0004:",
            "rts",
            "nop",
            "dc.l $00000000",
            "dc.l loc_1_0004-*",
        ]
    );
}

#[test]
fn relocations_that_do_not_match_the_operand() {
    // An absolute address added to the PC, and a relative one used as an
    // absolute address, are not locations. Neither gets a wrong label.
    let first = TestHunk {
        relocations: &[(1, 2)],
        pc_relative: &[(1, 8)],
        ..code(&[0x61FF, 0, 4, 0x4EB9, 0, 4])
    };
    let text = lines(&[first, data(&[0; 8])]);
    assert_eq!(text[..2], ["bsr $00000006", "jsr $00000004"]);
}

#[test]
fn relocated_outer_displacements_and_long_immediates() {
    let words = [
        0x2030, 0x0153, 0, 4, //             00 move.l ([a0],data+4),d0
        0x2030, 0x0173, 0, 0, 0, 4, //       08 move.l ([data,a0],data+4),d0
        0x2030, 0x0163, 8, 0, 4, //          14 move.l ([8,a0],data+4),d0
        0x4808, 0, 4, //                     1E link.l a0,#data+4
        0x50FB, 0, 4,      //                     24 trapt.l #data+4
        0x4E71, //                           2A nop
    ];
    let first = TestHunk {
        relocations: &[
            (1, 4),
            (1, 0x0C),
            (1, 0x10),
            (1, 0x1A),
            (1, 0x20),
            (1, 0x26),
        ],
        ..code(&words)
    };
    let text = lines(&[first, data(&[0; 8])]);
    assert_eq!(
        text[..6],
        [
            "move.l ([0,a0],dat_0004),d0",
            "move.l ([dat_0000,a0],dat_0004),d0",
            "move.l ([8,a0],dat_0004),d0",
            "link.l a0,#dat_0004",
            "trapt.l #dat_0004",
            "nop",
        ]
    );
}

#[test]
fn operands_after_a_register_word() {
    // The PC is the address of the operand's own extension word
    let words = [
        0x4C3A, 0x1000, 0x000C, //    00 mulu.l (12,pc),d1
        0x4C7C, 0x1002, 0, 4,      //      06 divul.l #data+4,d2:d1
        0x4E71, //                    0E nop
        0x4E75, 0x4E71, //            10 rts, nop
    ];
    let first = TestHunk {
        relocations: &[(1, 0x0A)],
        ..code(&words)
    };
    let text = lines(&[first, data(&[0; 8])]);
    assert_eq!(
        text[..5],
        [
            "mulu.l (loc_0010,pc),d1",
            "divul.l #dat_0004,d2:d1",
            "nop",
            "loc_0010:",
            "rts",
        ]
    );
}

#[test]
fn pointers_in_reserved_memory() {
    // The loader relocates memory that the file does not store. One pointer
    // starts in the last stored word.
    let first = TestHunk {
        alloc: Some(4),
        relocations: &[(1, 6), (1, 12)],
        ..code(&[0x4E71, 0x4E71, 0x4E75, 0])
    };
    let second = TestHunk {
        alloc: Some(4),
        relocations: &[(0, 8)],
        ..data(&[1, 2, 3, 4])
    };
    let bss = TestHunk {
        kind: BSS,
        alloc: Some(2),
        relocations: &[(1, 4)],
        ..Default::default()
    };
    assert_eq!(
        lines(&[first, second, bss]),
        [
            "loc_0000:",
            "nop",
            "nop",
            "rts",
            "dc.l dat_0000",
            "ds.b 2",
            "dc.l dat_0000",
            "dat_0000:",
            "dc.l $01020304",
            "ds.b 4",
            "dc.l loc_0000",
            "ds.b 4",
            "ds.b 4",
            "dc.l dat_0000",
        ]
    );
}

#[test]
fn targets_inside_a_line_are_relative_to_it() {
    // A branch and a symbol inside the first instruction, and a pointer into
    // the middle of another pointer
    let first = TestHunk {
        relocations: &[(0, 8), (0, 12)],
        symbols: &[(b"skip", 4)],
        ..code(&[0x203C, 0x4E71, 0x4E71, 0x60F9, 0, 0x0A, 0, 0x04])
    };
    assert_eq!(
        lines(&[first]),
        [
            "loc_0000:",
            "skip equ loc_0000+4",
            "move.l #$4E714E71,d0",
            "bra loc_0000+1",
            "loc_0008:",
            "dc.l loc_0008+2",
            "dc.l skip",
        ]
    );
}

#[test]
fn addresses_outside_the_hunk() {
    // Relocated pointers past the end and before the start; a branch far away
    let first = TestHunk {
        relocations: &[(1, 0), (1, 4), (1, 8)],
        ..code(&[0, 4, 0, 6, 0xFFFF, 0xFFFE, 0x6000, 0x7000])
    };
    assert_eq!(
        lines(&[first, data(&[0; 4])]),
        [
            "dc.l dat_0004",
            "dc.l dat_0004+2",
            "dc.l dat_0000-2",
            "bra $0000700E",
            "dat_0000:",
            "dc.l $00000000",
            "dat_0004:",
        ]
    );
}

#[test]
fn data_is_divided_at_labels() {
    // A pointer into the middle of a string divides it
    let mut bytes = b"first,second\0\0".to_vec();
    bytes.extend([0xAA, 0xBB]); // 0E
    bytes.extend([0, 0, 0, 6]); // 10 pointer to "second"
    bytes.extend([1, 2, 3, 4]); // 14
    let hunk = TestHunk {
        alloc: Some(8),
        relocations: &[(0, 0x10)],
        symbols: &[(b"text", 0), (b"also", 0), (b"tail", 0x1C)],
        ..data(&bytes)
    };
    assert_eq!(
        lines(&[hunk]),
        [
            "text:",
            "also:",
            "dc.b \"first,\"",
            "dat_0006:",
            "dc.b \"second\",0,0",
            "dc.b $AA",
            "dc.b $BB",
            "dc.l dat_0006",
            "dc.l $01020304",
            "ds.b 4",
            "tail:",
            "ds.b 4",
        ]
    );
}

#[test]
fn a_pointer_ends_a_string() {
    // The pointer's bytes look like text
    let hunk = TestHunk {
        relocations: &[(0, 4)],
        ..data(b"abcdefghijkl\0\0\0\0")
    };
    let text = lines(&[hunk]);
    assert_eq!(text[0], "dc.l $61626364");
    assert!(text[1].starts_with("dc.l dat_0010+"), "{text:?}");
    assert_eq!(text[2], "dc.b \"ijkl\",0,0");
}

#[test]
fn caller_can_name_locations() {
    struct Names;
    impl SymbolResolver for Names {
        fn resolve_lvo(&self, _offset: i16) -> Option<String> {
            None
        }

        fn resolve_address(&self, address: HunkAddress) -> Option<String> {
            let main = HunkAddress { hunk: 1, offset: 2 };
            (address == main).then(|| "main".to_string())
        }
    }
    let first = TestHunk {
        relocations: &[(1, 2)],
        ..code(&[0x4EF9, 0, 2, 0x4E71])
    };
    let hunks = [first, code(&[0x4E71, 0x4E75])];
    assert_eq!(
        lines_with(&hunks, Some(&Names)),
        ["jmp main", "nop", "nop", "main:", "rts"]
    );
}

#[test]
fn every_label_is_defined_in_random_files() {
    // xorshift, so that failures can be repeated
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = |limit: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u32 % limit
    };
    for _ in 0..2000 {
        let size = 64;
        let kinds = [CODE, [CODE, DATA][random(2) as usize], DATA, BSS];
        let allocs = kinds.map(|_| size / 4 + random(4));
        let mut sites = |alloc: u32, most: u32| -> Vec<(u32, u32)> {
            let count = random(most);
            (0..count)
                .map(|_| (random(4), random(alloc * 4 - 3)))
                .collect()
        };
        let absolute = allocs.map(|alloc| sites(alloc, 8));
        let pc_relative = allocs.map(|alloc| sites(alloc, 4));
        let hunks: Vec<_> = (0..kinds.len())
            .map(|i| {
                let mut bytes: Vec<u8> = (0..size).map(|_| random(256) as u8).collect();
                for &(_, site) in absolute[i].iter().chain(&pc_relative[i]) {
                    let target = (random(size + 8) as i32 - 4).to_be_bytes();
                    if let Some(longword) = bytes.get_mut(site as usize..site as usize + 4) {
                        longword.copy_from_slice(&target);
                    }
                }
                TestHunk {
                    kind: kinds[i],
                    alloc: Some(allocs[i]),
                    bytes: if kinds[i] == BSS { Vec::new() } else { bytes },
                    relocations: &absolute[i],
                    pc_relative: &pc_relative[i],
                    symbols: &[],
                }
            })
            .collect();
        lines(&hunks);
    }
}
