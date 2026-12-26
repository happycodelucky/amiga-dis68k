//! Object files and link libraries, assembled by hand.
//!
//! The layouts follow the linker vlink and the assembler vasm. See
//! docs/research/amiga-hunk-format.md.

use dis68k::{
    generate_listing, parse_hunk_file, parse_object_file, Error, FileKind, HunkFile, HunkWarning,
    ListingOptions, LvoResolver, RelocationKind,
};

const UNIT: u32 = 0x3E7;
const NAME: u32 = 0x3E8;
const CODE: u32 = 0x3E9;
const DATA: u32 = 0x3EA;
const BSS: u32 = 0x3EB;
const SYMBOL: u32 = 0x3F0;
const EXT: u32 = 0x3EF;
const END: u32 = 0x3F2;
const LIB: u32 = 0x3FA;
const INDEX: u32 = 0x3FB;

/// Builds a file from longwords and names.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn longs(mut self, longs: &[u32]) -> Self {
        self.0.extend(longs.iter().flat_map(|l| l.to_be_bytes()));
        self
    }

    /// Words, filled up to a longword.
    fn words(mut self, words: &[u16]) -> Self {
        self.0.extend(words.iter().flat_map(|w| w.to_be_bytes()));
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        self
    }

    /// A length in longwords, with `flags` in its top byte, then a name.
    fn name(mut self, flags: u32, name: &str) -> Self {
        let longs = name.len().div_ceil(4);
        self = self.longs(&[flags << 24 | longs as u32]);
        self.0.extend(name.as_bytes());
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        self
    }

    fn unit(self, name: &str) -> Self {
        self.longs(&[UNIT]).name(0, name)
    }

    /// The type, size and contents of a hunk.
    fn hunk(self, kind: u32, words: &[u16]) -> Self {
        let longs = words.len().div_ceil(2) as u32;
        self.longs(&[kind, longs]).words(words)
    }

    /// A HUNK_EXT reference or, with `common`, a common symbol.
    fn reference(self, kind: u32, name: &str, common: Option<u32>, offsets: &[u32]) -> Self {
        let out = self.name(kind, name);
        let out = out.longs(common.as_slice());
        out.longs(&[offsets.len() as u32]).longs(offsets)
    }
}

fn listing(file: &HunkFile) -> Vec<String> {
    let options = ListingOptions {
        show_hex: false,
        show_addresses: false,
        show_line_numbers: false,
        ..Default::default()
    };
    generate_listing(file, &options, Some(&LvoResolver))
        .into_iter()
        .map(|line| line.text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty())
        .collect()
}

fn only_unit(data: &[u8]) -> HunkFile {
    let mut units = parse_object_file(data).unwrap();
    assert_eq!(units.len(), 1);
    units.remove(0)
}

/// Check the lines after the header of the first section.
#[track_caller]
fn assert_body(file: &HunkFile, expected: &[&str]) {
    let lines = listing(file);
    let start = lines.iter().position(|line| line.contains("SECTION"));
    assert_eq!(lines[start.unwrap() + 1..], *expected);
}

#[test]
fn an_object_shows_what_it_needs_and_defines() {
    let file = Bytes::default()
        .unit("main.c")
        .longs(&[NAME])
        .name(0, "text")
        .hunk(
            CODE,
            &[
                0x4EB9, 0, 0, // jsr _printf
                0x6100, 0, // bsr.w _helper
                0x2C79, 0, 0, // movea.l _DOSBase,a6
                0x4EAE, 0xFFE2, // jsr -30(a6)
                0x202C, 4, // move.l (_count+4,a4),d0
                0x4EAE, 0, // jsr (_LVOClose,a6)
                0x3038, 0, // move.w (_tiny).w,d0
                0x41F9, 0, 2, // lea hunk 1+2,a0
                0x4E75,
            ],
        )
        .longs(&[0x3EC, 1, 1, 34, 0])
        .longs(&[EXT])
        .name(1, "_main")
        .longs(&[0])
        .name(2, "_LVOWrite")
        .longs(&[-48i32 as u32])
        .reference(129, "_printf", None, &[2])
        .reference(131, "_helper", None, &[8])
        .reference(129, "_DOSBase", None, &[12])
        .reference(134, "_count", None, &[22])
        .reference(134, "_LVOClose", None, &[26])
        .reference(138, "_tiny", None, &[30])
        .longs(&[0, END])
        .hunk(DATA, &[1, 2])
        .longs(&[SYMBOL])
        .name(0, "value")
        .longs(&[2, 0, END])
        .0;

    assert_eq!(FileKind::of(&file), Some(FileKind::Object));
    let unit = only_unit(&file);
    assert!(unit.warnings.is_empty(), "{:?}", unit.warnings);
    assert_eq!(unit.unit.as_deref(), Some("main.c"));
    assert_eq!(unit.hunks[0].name.as_deref(), Some("text"));
    let lines = listing(&unit);
    assert_eq!(lines[0], "; Amiga Object File Disassembly: unit main.c");
    assert_body(
        &unit,
        &[
            "; Symbols:",
            "; $00000000 _main",
            "xdef _main",
            "xdef _LVOWrite",
            "xref _DOSBase",
            "xref _LVOClose",
            "xref _count",
            "xref _helper",
            "xref _printf",
            "xref _tiny",
            "_LVOWrite equ -48",
            "; Function, exported",
            "_main:",
            "jsr _printf",
            "bsr _helper",
            "movea.l _DOSBase,a6",
            "jsr (-30,a6) ; _LVOOpen",
            "move.l (_count+4,a4),d0",
            "jsr (_LVOClose,a6)",
            "move.w (_tiny).w,d0",
            "lea.l value,a0",
            "rts",
            "; ──── SECTION hunk_1, DATA (hunk 1, 4 bytes, mem=ANY) ────",
            "; Symbols:",
            "; $00000002 value",
            "dc.w $0001",
            "value:",
            "dc.w $0002",
        ],
    );
}

#[test]
fn every_relocation_type_is_read() {
    use RelocationKind::{Absolute, DataRelative, PcRelative};
    let tables = [
        (0x3EC, Absolute, 4),
        (0x3FE, Absolute, 2),
        (0x3FD, PcRelative, 4),
        (0x3ED, PcRelative, 2),
        (0x3EE, PcRelative, 1),
        (0x3F7, DataRelative, 4),
        (0x3F8, DataRelative, 2),
        (0x3F9, DataRelative, 1),
    ];
    for (id, kind, width) in tables {
        let file = Bytes::default()
            .unit("")
            .hunk(DATA, &[0; 4])
            .longs(&[id, 2, 0, 0, 4, 0, END])
            .0;
        let unit = only_unit(&file);
        assert!(unit.warnings.is_empty());
        let [group] = &unit.hunks[0].relocations[..] else {
            panic!("{id:X}")
        };
        assert_eq!((group.kind, group.width), (kind, width), "{id:X}");
        assert_eq!(group.offsets, [0, 4]);
    }
    // Only this one has short entries
    let file = Bytes::default()
        .unit("")
        .hunk(DATA, &[0; 4])
        .longs(&[0x3FC])
        .words(&[2, 0, 0, 4, 0])
        .longs(&[END])
        .0;
    let group = &only_unit(&file).hunks[0].relocations[0];
    assert_eq!((group.kind, group.width), (Absolute, 4));
    assert_eq!(group.offsets, [0, 4]);
}

#[test]
fn every_reference_type_is_read() {
    use RelocationKind::{Absolute, DataRelative, PcRelative};
    let types = [
        (129, Absolute, 4, None),
        (130, Absolute, 4, Some(12)),
        (131, PcRelative, 2, None),
        (132, PcRelative, 1, None),
        (133, DataRelative, 4, None),
        (134, DataRelative, 2, None),
        (135, DataRelative, 1, None),
        (136, PcRelative, 4, None),
        (137, PcRelative, 4, Some(12)),
        (138, Absolute, 2, None),
        (139, Absolute, 1, None),
        (208, DataRelative, 4, Some(12)),
        (209, DataRelative, 2, Some(12)),
        (210, DataRelative, 1, Some(12)),
    ];
    let mut file = Bytes::default().unit("").hunk(DATA, &[0; 4]).longs(&[EXT]);
    for (id, _, _, common) in types {
        file = file.reference(id, "name", common, &[0, 4]);
    }
    // The PowerPC has a type that means nothing here
    file = file.reference(229, "branch", None, &[0]);
    let unit = only_unit(&file.longs(&[0, END]).0);
    let expected = [HunkWarning::SkippedReference {
        hunk: 0,
        raw_type: 229,
    }];
    assert_eq!(unit.warnings, expected);
    let found = &unit.hunks[0].external_references;
    assert_eq!(found.len(), types.len());
    for (reference, (id, kind, width, common)) in found.iter().zip(types) {
        assert_eq!(reference.name, "name");
        assert_eq!((reference.kind, reference.width), (kind, width), "{id}");
        assert_eq!(reference.common_size, common, "{id}");
        assert_eq!(reference.offsets, [0, 4], "{id}");
    }
}

#[test]
fn data_shows_the_size_and_kind_of_each_field() {
    let file = Bytes::default()
        .unit("")
        .hunk(DATA, &[0, 8, 0xFFFE, 0, 3, 0x0500, 0, 0])
        .longs(&[EXT])
        .reference(129, "long", None, &[0])
        .reference(131, "near", None, &[4])
        .reference(134, "small", None, &[8])
        .reference(139, "byte", None, &[10])
        .longs(&[0, END])
        .0;
    assert_body(
        &only_unit(&file),
        &[
            "xref byte",
            "xref long",
            "xref near",
            "xref small",
            "dc.l long+8",
            "dc.w near-2-*",
            "dc.w $0000",
            "dc.w small+3 ; relative to the data pointer",
            "dc.b byte+5",
            "dc.b $00",
            "dc.l $00000000",
        ],
    );
}

#[test]
fn relocated_branches_lead_to_other_hunks() {
    let file = Bytes::default()
        .unit("")
        .hunk(CODE, &[0x6100, 0, 0x4E75])
        .longs(&[0x3ED, 1, 1, 2, 0, END])
        .hunk(CODE, &[0x7001, 0x4E75])
        .longs(&[END])
        .0;
    let lines = listing(&only_unit(&file));
    let expected = [
        "bsr loc_1_0000",
        "loc_1_0000:",
        "; Function, called from hunk 0 00000000",
    ];
    for line in expected {
        assert!(lines.contains(&line.to_string()), "{lines:?}");
    }
}

#[test]
fn small_data_operands_name_local_variables() {
    let file = Bytes::default()
        .unit("")
        .hunk(CODE, &[0x202C, 4, 0x4E75])
        .longs(&[0x3F8, 1, 1, 2, 0, END])
        .longs(&[BSS, 2, SYMBOL])
        .name(0, "counter")
        .longs(&[4, 0, END])
        .0;
    let lines = listing(&only_unit(&file));
    let expected = "move.l (counter,a4),d0".to_string();
    assert!(lines.contains(&expected), "{lines:?}");
}

#[test]
fn both_memory_bits_mean_that_attributes_follow() {
    let file = Bytes::default()
        .unit("")
        .longs(&[0xC000_0000 | DATA, 0x0001_0002, 1, 7, END])
        .0;
    let hunk = &only_unit(&file).hunks[0];
    assert_eq!(hunk.data, [0, 0, 0, 7]);
}

#[test]
fn joined_objects_are_separate_units() {
    let file = Bytes::default()
        .unit("one")
        .hunk(CODE, &[0x4E75])
        .longs(&[END])
        .unit("two")
        .hunk(DATA, &[1])
        .longs(&[END])
        .0;
    let units = parse_object_file(&file).unwrap();
    let names: Vec<_> = units.iter().map(|unit| unit.unit.as_deref()).collect();
    assert_eq!(names, [Some("one"), Some("two")]);
    assert_eq!(units[1].hunks[0].index, 0);
}

/// Two units: `open` with a code hunk, and `data` with a data and a BSS hunk.
fn library() -> Vec<u8> {
    let body = Bytes::default()
        .hunk(CODE, &[0x4EB9, 0, 0, 0x4E75])
        .longs(&[EXT])
        .reference(129, "_puts", None, &[2])
        .longs(&[0, END])
        .hunk(DATA, &[1, 2])
        .longs(&[END, BSS, 4, END])
        .0;
    let second = 4 + 6 + 2;

    // Position 0 is the empty name
    let names = b"\0open\0_open\0_puts\0data\0_value\0_LVOOpen\0_Mask\0\0";
    let mut index = Vec::new();
    index.extend((names.len() as u16).to_be_bytes());
    index.extend(names);
    let at = |name: &str| {
        let text = String::from_utf8_lossy(names);
        text.find(&format!("\0{name}\0")).unwrap() as u16 + 1
    };
    let words = [
        // Name, position and hunks of the unit
        &[at("open"), 0, 1][..],
        // Name, size, type and references of the hunk, then its definitions
        &[0, 2, 0x3E9, 1, at("_puts"), 1, at("_open"), 0, 1],
        &[at("data"), second, 2],
        &[0, 1, 0x3EA, 0, 3, at("_value"), 2, 1],
        // Absolute values: -30, and 0x123456
        &[at("_LVOOpen"), 0xFFE2, 0xFF42, at("_Mask"), 0x3456, 0x1202],
        &[0, 4, 0x3EB, 0, 0],
    ];
    index.extend(words.concat().iter().flat_map(|w| w.to_be_bytes()));
    index.resize(index.len().next_multiple_of(4), 0);

    let mut file = Bytes::default().longs(&[LIB, body.len() as u32 / 4]).0;
    file.extend(body);
    let mut file = Bytes(file).longs(&[INDEX, index.len() as u32 / 4]).0;
    file.extend(index);
    file
}

#[test]
fn a_library_takes_names_from_its_index() {
    let file = library();
    assert_eq!(FileKind::of(&file), Some(FileKind::LinkLibrary));
    let units = parse_object_file(&file).unwrap();
    let names: Vec<_> = units.iter().map(|unit| unit.unit.as_deref()).collect();
    assert_eq!(names, [Some("open"), Some("data")]);
    assert_body(
        &units[0],
        &[
            "; Symbols:",
            "; $00000000 _open",
            "xdef _open",
            "xref _puts",
            "; Function, exported",
            "_open:",
            "jsr _puts",
            "rts",
        ],
    );
    let hunks = &units[1].hunks;
    assert_eq!(hunks.len(), 2);
    assert_eq!((hunks[1].index, hunks[1].alloc_size), (1, 16));
    let absolute = hunks[0].absolute_symbols.iter();
    let absolute: Vec<_> = absolute.map(|s| (s.name.as_str(), s.value)).collect();
    assert_eq!(absolute, [("_LVOOpen", -30), ("_Mask", 0x12_3456)]);
    assert_eq!(hunks[0].symbols[0].name, "_value");
    assert!(hunks[0].symbols[0].exported);
}

#[test]
fn cut_files_are_errors() {
    let file = library();
    for length in 0..file.len() {
        // The end of the last unit can be left out without a sign of it
        assert!(parse_object_file(&file[..length]).is_err(), "{length}");
    }
}

#[test]
fn each_parser_rejects_the_other_kind() {
    let object = Bytes::default().unit("a").longs(&[CODE, 0, END]).0;
    assert!(parse_hunk_file(&object).is_err());
    let executable = Bytes::default().longs(&[0x3F3, 0, 0, 0, 0]).0;
    let error = Error::from(parse_object_file(&executable).unwrap_err());
    assert!(error.to_string().contains("000003F3"), "{error}");
    assert_eq!(FileKind::of(&executable), Some(FileKind::Executable));
    assert_eq!(FileKind::of(b"abc"), None);
}

/// Every operand that can hold a symbol keeps its instruction.
#[test]
fn symbols_in_short_operands() {
    let cases: &[(&[u16], u32, u32, &str)] = &[
        (&[0x0800, 0], 139, 3, "btst #_x,d0"),
        (&[0x08D0, 0], 139, 3, "bset #_x,(a0)"),
        (&[0x4E55, 0], 138, 2, "link.w a5,#_x"),
        (&[0x0108, 0], 138, 2, "movep.w (_x,a0),d0"),
        (&[0x0188, 0], 138, 2, "movep.w d0,(_x,a0)"),
        (&[0x4E72, 0], 138, 2, "stop #_x"),
        (&[0x003C, 0], 139, 3, "ori.b #_x,ccr"),
        (&[0x303C, 0], 138, 2, "move.w #_x,d0"),
        // Type 131 where the operand cannot use a distance from itself
        (&[0x4EAE, 0], 131, 2, "jsr (_x,a6)"),
        (&[0x303C, 0], 131, 2, "move.w #_x,d0"),
        (&[0x4EBA, 0], 131, 2, "jsr (_x,pc)"),
    ];
    for &(words, kind, offset, expected) in cases {
        let words = [words, &[0x4E75, 0x4E71]].concat();
        let file = Bytes::default()
            .unit("")
            .hunk(CODE, &words)
            .longs(&[EXT])
            .reference(kind, "_x", None, &[offset])
            .longs(&[0, END])
            .0;
        let lines = listing(&only_unit(&file));
        assert!(lines.contains(&expected.to_string()), "{lines:?}");
        assert!(lines.contains(&"rts".to_string()), "{lines:?}");
    }
}

/// Whether a call is named after the library whose name `_name` points to.
/// `types` are those of the symbols `_name` at 0 and `_text` at 4.
fn library_in_a_variable(types: [u32; 2], stores: bool) -> bool {
    let store: &[u16] = match stores {
        // move.l #_text,_name
        true => &[0x23FC, 0, 4, 0, 0],
        false => &[0x7001; 5],
    };
    let load = [
        0x2279, 0, 0, // movea.l _name,a1
        0x2C78, 4, // movea.l 4.w,a6
        0x4EAE, 0xFDD8, // jsr     (-552,a6)
        0x2C40, // movea.l d0,a6
        0x4EAE, 0xFFE2, // jsr     (-30,a6)
        0x4E75,
    ];
    let pointers: &[u32] = match stores {
        true => &[0x3EC, 3, 1, 2, 6, 12, 0],
        false => &[0x3EC, 1, 1, 12, 0],
    };
    let start = if stores { 0 } else { 4 };
    let file = Bytes::default()
        .unit("")
        .hunk(CODE, &[store, &load].concat())
        .longs(pointers)
        .longs(&[EXT])
        .name(1, "_start")
        .longs(&[0, 0, END])
        .hunk(
            DATA,
            &[0, start, 0x646F, 0x732E, 0x6C69, 0x6272, 0x6172, 0x7900],
        )
        .longs(if stores { &[] } else { &[0x3EC, 1, 1, 0, 0] })
        .longs(&[EXT])
        .name(types[0], "_name")
        .longs(&[0])
        .name(types[1], "_text")
        .longs(&[4, 0, END])
        .0;
    let lines = listing(&only_unit(&file));
    lines.contains(&"jsr (-30,a6) ; _LVOOpen".to_string())
}

#[test]
fn other_units_can_change_exported_variables() {
    // 0 is a symbol for debuggers, and 1 is exported
    assert!(library_in_a_variable([0, 0], false));
    assert!(library_in_a_variable([0, 1], false));
    assert!(!library_in_a_variable([1, 0], false));
    // What this unit stores there still counts
    assert!(library_in_a_variable([1, 0], true));
}

/// A library with one long name that every definition uses.
#[test]
fn names_in_an_index_cannot_fill_memory() {
    let library = |length: usize, definitions: u16| {
        let mut names = vec![b'a'; length];
        names.resize((length + 1).next_multiple_of(2), 0);
        let end = names.len() as u16 - 1;
        let mut index = Vec::from((names.len() as u16).to_be_bytes());
        index.extend(names);
        let mut words = vec![end, 0, 1, end, 1, 0x3E9, 0, definitions];
        words.extend((0..definitions).flat_map(|value| [0, value, 1]));
        index.extend(words.iter().flat_map(|word| word.to_be_bytes()));
        index.resize(index.len().next_multiple_of(4), 0);
        let mut file = Bytes::default()
            .longs(&[LIB, 4])
            .hunk(CODE, &[0x4E75, 0x4E71])
            .longs(&[END, INDEX, index.len() as u32 / 4])
            .0;
        file.extend(index);
        parse_object_file(&file)
    };
    let units = library(200, 1000).unwrap();
    assert_eq!(units[0].hunks[0].symbols.len(), 1000);
    let error = library(60_000, 8000).unwrap_err().to_string();
    assert!(error.contains("repeats too often"), "{error}");
}
