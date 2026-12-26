//! What a listing works out about a program: which bytes are code, where jumps
//! through tables go, and what calls and operands mean.

use dis68k::{
    disassemble, generate_listing, parse_hunk_file, CpuVariant, HunkAddress, ListingOptions,
    LvoResolver, RowKind,
};

mod common;
use common::{build, code, data, TestHunk, BSS};

fn listing(hunks: &[TestHunk<'_>], show_columns: bool) -> Vec<String> {
    let file = parse_hunk_file(&build(hunks)).unwrap();
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);
    let options = ListingOptions {
        show_hex: show_columns,
        show_addresses: show_columns,
        show_line_numbers: false,
        cpu: CpuVariant::M68020,
        ..Default::default()
    };
    generate_listing(&file, &options, Some(&LvoResolver))
        .into_iter()
        .map(|line| line.text)
        .collect()
}

/// The lines of a listing without headers and labels, and with runs of spaces
/// removed.
fn lines(hunks: &[TestHunk<'_>]) -> Vec<String> {
    listing(hunks, false)
        .iter()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty() && !line.starts_with(';') && !line.ends_with(':'))
        .collect()
}

/// The comments beside instructions.
fn comments(hunks: &[TestHunk<'_>]) -> Vec<String> {
    lines(hunks)
        .iter()
        .filter_map(|line| Some(line.split_once(" ; ")?.1.to_string()))
        .collect()
}

fn text(string: &str) -> Vec<u16> {
    assert_eq!(string.len() % 2, 0);
    let bytes = string.as_bytes().chunks(2);
    bytes
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect()
}

#[test]
fn text_and_padding_are_not_code() {
    let mut words = vec![
        0x41FA, 0x0008, // 00 lea text(pc),a0
        0x4E75, //         04 rts
        0x7001, 0x4E75, // 06 a function that nothing calls
    ];
    words.extend(text("Hello\n\x1B[1m\0\0"));
    words.extend([0; 10]);
    words.push(0x4E71); // fills the last longword
    assert_eq!(
        lines(&[code(&words)]),
        [
            "lea.l (loc_000A,pc),a0",
            "rts",
            "moveq #1,d0",
            "rts",
            "dc.b \"Hello\",10,$1B,\"[1m\",0,0",
            "dcb.b 20,$00",
            "dc.w $4E71",
        ]
    );
}

#[test]
fn pointers_lead_to_code_only_if_it_decodes() {
    let first = TestHunk {
        relocations: &[(1, 2), (1, 8)],
        ..code(&[
            0x2F3C, 0, 0, // move.l #good,-(sp)
            0x2F3C, 0, 4, // move.l #bad,-(sp)
            0x4E75, 0x4E71,
        ])
    };
    // bad: moveq #0,d0, then a word that is not an instruction
    let second = code(&[0x7001, 0x4E75, 0x7000, 0xFFFF]);
    let lines = lines(&[first, second]);
    assert_eq!(lines[4..], ["moveq #1,d0", "rts", "dc.l $7000FFFF"]);
}

#[test]
fn branch_out_of_the_hunk_is_not_code() {
    let words = [
        0x41FA, 0x0006, // 00 lea table(pc),a0
        0x4E75, 0x4E71, // 04
        0x6000, 0x7000, // 08 also means bra $700A
    ];
    assert_eq!(
        lines(&[code(&words)])[2..],
        ["dc.w $4E71", "dc.l $60007000"]
    );
}

#[test]
fn code_cannot_start_inside_a_pointer() {
    let words = [
        0x6004, // 00 bra.s 06
        0x4E71, // 02
        0x0000, 0x4E71, // 04 a pointer
        0x4E75, 0x4E71, // 08
    ];
    let hunk = TestHunk {
        relocations: &[(1, 4)],
        ..code(&words)
    };
    assert_eq!(
        lines(&[hunk, data(&[0; 4])])[..3],
        ["bra loc_0004+2", "dc.w $4E71", "dc.l dat_0004+20077"]
    );
}

/// Where the entries of a jump table go, with a target at each `moveq`.
fn jump_table(setup: &[u16], base: usize) -> Vec<String> {
    let table = setup.len() * 2;
    let mut words = setup.to_vec();
    let target = |n: usize| (table + 6 + 4 * n - base) as u16;
    words.extend([target(0), target(2), target(1)]);
    words.extend([0x7000, 0x4E75, 0x7001, 0x4E75, 0x7002, 0x4E75]);
    words.resize(words.len().next_multiple_of(2), 0x4E71);
    let lines = lines(&[code(&words)]);
    for number in 0..3 {
        let target = format!("moveq #{number},d0");
        assert!(lines.contains(&target), "{target} in {lines:#?}");
    }
    let entries = lines
        .into_iter()
        .filter(|line| line.starts_with("dc.w loc"));
    entries.collect()
}

#[test]
fn jump_tables() {
    let pc_relative = [
        0xD040, //         00 add.w  d0,d0
        0x303B, 0x0006, // 02 move.w table(pc,d0.w),d0
        0x4EFB, 0x0002, // 06 jmp    table(pc,d0.w)
    ];
    assert_eq!(
        jump_table(&pc_relative, 10),
        [
            "dc.w loc_0010-loc_000A",
            "dc.w loc_0018-loc_000A",
            "dc.w loc_0014-loc_000A"
        ]
    );
    let loaded = [
        0x41FA, 0x000A, // 00 lea    table(pc),a0
        0x3030, 0x0000, // 04 move.w (a0,d0.w),d0
        0x4EF0, 0x0000, // 08 jmp    (a0,d0.w)
    ];
    assert_eq!(jump_table(&loaded, 12).len(), 3);
    let added = [
        0x41FA, 0x0008, // 00 lea    table(pc),a0
        0xD0F0, 0x0000, // 04 adda.w (a0,d0.w),a0
        0x4ED0, //         08 jmp    (a0)
    ];
    assert_eq!(jump_table(&added, 10).len(), 3);
}

#[test]
fn checked_index_limits_a_jump_table() {
    // The words after the two entries would be valid offsets too
    let words = [
        0x0C40, 0x0002, // 00 cmpi.w #2,d0
        0x640E, //         04 bcc.s  $14
        0xD040, //         06 add.w  d0,d0
        0x303B, 0x0006, // 08 move.w table(pc,d0.w),d0
        0x4EFB, 0x0002, // 0C jmp    table(pc,d0.w)
        0x0008, 0x0006, // 10 table
        0x4E75, //         14
        0x0004, //         16
        0x4E75, 0x4E71, // 18
    ];
    let lines = lines(&[code(&words)]);
    let count = lines.iter().filter(|line| line.starts_with("dc.w loc"));
    assert_eq!(count.count(), 2, "{lines:#?}");
}

/// How many entries a table of two has in a listing, if `setup` leaves the
/// index in D0. What follows the table would be valid entries too.
fn table_before_code(setup: &[u16]) -> usize {
    let mut words = setup.to_vec();
    let branch = words
        .iter()
        .position(|&word| word == 0x6400 || word == 0x6200);
    let after = |at: usize, words: &[u16]| (2 * (words.len() + 4) - at) as u16;
    let branch = branch.unwrap();
    // To the first target, which comes before the table
    words[branch] |= after(2 * branch + 2, &words);
    words.extend([0x4EFB, 0x0006]); // jmp table(pc,d0.w)
    words.extend([0x4E75, 0x4E75]); // two targets
    words.extend([0xFFFC, 0xFFFE]); // table
    words.extend([0xFFFC, 0xFFFE, 0x4E75]);
    words.resize(words.len().next_multiple_of(2), 0x4E71);
    let lines = lines(&[code(&words)]);
    let entries = lines.iter().filter(|line| line.starts_with("dc.w loc"));
    entries.count()
}

#[test]
fn limit_of_a_jump_table_depends_on_the_scale_of_its_index() {
    let load = [0x303B, 0x000A]; // move.w table(pc,d0.w),d0
    let entries = |check: &[u16], scale: &[u16]| table_before_code(&[check, scale, &load].concat());
    let doubled = [0xD040]; // add.w d0,d0
    let shifted = [0xE348]; // lsl.w #1,d0
    let extended = [0x48C0]; // ext.l d0

    // cmpi.w #n,d0; bcc.s or bhi.s
    assert_eq!(entries(&[0x0C40, 2, 0x6400], &doubled), 2);
    assert_eq!(entries(&[0x0C40, 2, 0x6400], &shifted), 2);
    assert_eq!(entries(&[0x0C40, 1, 0x6200], &doubled), 2);

    // The index is already in bytes when it is checked
    assert_eq!(entries(&[0xD040, 0x0C40, 4, 0x6400], &[]), 2);
    assert_eq!(entries(&[0xD040, 0x0C40, 4, 0x6400], &extended), 2);
    assert_eq!(entries(&[0xD040, 0x0C40, 3, 0x6400], &[]), 2);
    assert_eq!(entries(&[0xD040, 0x0C40, 2, 0x6200], &[]), 2);

    // The operand scales it: move.w table(pc,d0.w*2),d0
    let scaled = [0x0C40, 2, 0x6400, 0x303B, 0x020A];
    assert_eq!(table_before_code(&scaled), 2);
}

#[test]
fn limit_of_a_table_of_branches_is_in_bytes() {
    let words = [
        0x0C40, 0x0004, // 00 cmpi.w #4,d0
        0x640A, //         04 bcc.s  $10
        0x4EBB, 0x0002, // 06 jsr    table(pc,d0.w)
        0x60F4, //         0A table: bra.s $00
        0x60F2, //         0C bra.s  $00
        0x60F0, //         0E not in the table, though it is a branch too
        0x4E75, 0x4E71, // 10
    ];
    let file = parse_hunk_file(&build(&[code(&words)])).unwrap();
    let result = disassemble(&file, &ListingOptions::default(), None);
    let rows = result.hunks[0].rows.iter();
    let called = rows.filter(|row| row.function.as_ref().is_some_and(|f| !f.callers.is_empty()));
    let called: Vec<_> = called.map(|row| row.offset).collect();
    assert_eq!(called, [0x0A, 0x0C]);
}

#[test]
fn check_of_another_register_does_not_limit_a_jump_table() {
    let setup = [
        0x0C43, 0x0001, // 00 cmpi.w #1,d3
        0x64FA, //         04 bcc.s  $00
        0xD040, //         06 add.w  d0,d0
        0x303B, 0x0006, // 08 move.w table(pc,d0.w),d0
        0x4EFB, 0x0002, // 0C jmp    table(pc,d0.w)
    ];
    assert_eq!(jump_table(&setup, 16).len(), 3);

    // The register is replaced after the check
    let setup = [
        0x0C40, 0x0001, // 00 cmpi.w #1,d0
        0x64FA, //         04 bcc.s  $00
        0x3003, //         06 move.w d3,d0
        0x303B, 0x0006, // 08 move.w table(pc,d0.w),d0
        0x4EFB, 0x0002, // 0C jmp    table(pc,d0.w)
    ];
    assert_eq!(jump_table(&setup, 16).len(), 3);
}

#[test]
fn jump_table_after_its_targets_stops_at_code() {
    let mut words = vec![
        0x41FA, 0x0018, // 00 lea    function(pc),a0
        0x6008, //         04 bra.s  $0E
        0x7001, 0x4E75, // 06
        0x7002, 0x4E75, // 0A
        0x303B, 0x0006, // 0E move.w table(pc,d0.w),d0
        0x4EFB, 0x0002, // 12 jmp    table(pc,d0.w)
        0xFFF0, 0xFFF4, // 16 table
        0x2F0A, 0x245F, // 1A function: move.l a2,-(sp); movea.l (sp)+,a2
        0x4E75, //         1E
    ];
    // Something that $2F0A leads to if it is read as an offset
    words.resize(0x1900, 0x4E71);
    words.extend([0x4E75, 0x4E75]);
    let lines = lines(&[code(&words)]);
    let table = lines.iter().position(|line| line.starts_with("dc.w loc"));
    let after = &lines[table.unwrap() + 2..];
    assert_eq!(
        after[..3],
        ["move.l a2,-(sp)", "movea.l (sp)+,a2", "rts"],
        "{lines:#?}"
    );
}

#[test]
fn table_of_branches() {
    let words = [
        0x4EFB, 0x0002, // 00 jmp 4(pc,d0.w)
        0x6006, //         04 bra.s $0C
        0x6006, //         06 bra.s $0E
        0x6006, //         08 bra.s $10
        0xFFFF, //         0A
        0x4E75, 0x4E75, // 0C
        0x4E75, 0x4E71, // 10
    ];
    assert_eq!(
        lines(&[code(&words)]),
        [
            "jmp (loc_0004,pc,d0.w)",
            "bra loc_000C",
            "bra loc_000E",
            "bra loc_0010",
            "dc.w $FFFF",
            "rts",
            "rts",
            "rts",
            "nop",
        ]
    );
}

/// Open a library by the name in hunk 1, then run `rest`.
fn with_library(name: &str, rest: &[u16], relocations: &[(u32, u32)]) -> Vec<String> {
    let mut words = vec![
        0x2C78, 0x0004, //         00 movea.l 4.w,a6
        0x43F9, 0x0000, 0x0000, // 04 lea     name,a1
        0x7000, //                 0A moveq   #0,d0
        0x4EAE, 0xFDD8, //         0C jsr     OpenLibrary(a6)
    ];
    words.extend(rest); //         10
    words.resize(words.len().next_multiple_of(2), 0x4E71);
    let mut name = name.as_bytes().to_vec();
    name.resize((name.len() + 1).next_multiple_of(4), 0);
    let mut sites = vec![(1, 6)];
    sites.extend(relocations);
    let first = TestHunk {
        relocations: &sites,
        ..code(&words)
    };
    let variables = TestHunk {
        kind: BSS,
        alloc: Some(4),
        ..Default::default()
    };
    let mut comments = comments(&[first, data(&name), variables]);
    assert_eq!(comments.remove(0), "_LVOOpenLibrary");
    comments
}

#[test]
fn library_opened_by_name() {
    let call = [0x2C40, 0x4EAE, 0xFFE2, 0x4E75]; // movea.l d0,a6; jsr -30(a6)
    assert_eq!(with_library("dos.library", &call, &[]), ["_LVOOpen"]);
    assert_eq!(
        with_library("gadtools.library", &call, &[]),
        ["_LVOCreateGadgetA"]
    );
    assert!(with_library("mystery.library", &call, &[]).is_empty());
}

#[test]
fn library_base_kept_in_a_variable() {
    // Another function reads the variable
    let absolute = [
        0x23C0, 0, 0,      //      10 move.l  d0,variable
        0x6102, //            16 bsr.s   $1A
        0x4E75, //            18 rts
        0x2C79, 0, 0, //      1A movea.l variable,a6
        0x4EEE, 0xFFC4, //    20 jmp     -60(a6)
    ];
    let sites = [(2, 0x12), (2, 0x1C)];
    let named = with_library("dos.library", &absolute, &sites);
    assert_eq!(named, ["_LVOOutput"]);

    // The same through A4, and across a call that changes other registers
    let through_a4 = [
        0x49F9, 0, 0, //      10 lea     variables,a4
        0x2940, 0x0008, //    16 move.l  d0,8(a4)
        0x6102, //            1A bsr.s   $1E
        0x4E75, //            1C rts
        0x48E7, 0x0002, //    1E movem.l a6,-(sp)
        0x2C6C, 0x0008, //    22 movea.l 8(a4),a6
        0x6108, //            26 bsr.s   $30
        0x4EAE, 0xFFC4, //    28 jsr     -60(a6)
        0x2C5F, //            2C movea.l (sp)+,a6
        0x4E75, //            2E rts
        0x7205, 0x4E75, //    30 moveq   #5,d1; rts
    ];
    let named = with_library("dos.library", &through_a4, &[(2, 0x12)]);
    assert_eq!(named, ["_LVOOutput"]);
}

#[test]
fn library_that_is_not_certain() {
    // One path leaves ExecBase in A6, the other dos.library
    let either = [
        0x4A81, //         10 tst.l   d1
        0x6702, //         12 beq.s   $16
        0x2C40, //         14 movea.l d0,a6
        0x4EAE, 0xFFC4, // 16 jsr     -60(a6)
        0x4E75,
    ];
    assert!(with_library("dos.library", &either, &[]).is_empty());

    // The function that is called changes A6
    let changed = [
        0x2C40, //         10 movea.l d0,a6
        0x6106, //         12 bsr.s   $1A
        0x4EAE, 0xFFC4, // 14 jsr     -60(a6)
        0x4E75, //         18 rts
        0x2C41, 0x4E75, // 1A movea.l d1,a6; rts
    ];
    assert!(with_library("dos.library", &changed, &[]).is_empty());
}

#[test]
fn library_is_not_certain_after_a_shared_jump_table() {
    // One jump has ExecBase in A6, the other dos.library
    let offsets = [
        0x4A81, //         10 tst.l   d1
        0x6708, //         12 beq.s   $1C
        0x303B, 0x0010, // 14 move.w  table(pc,d0.w),d0
        0x4EFB, 0x000C, // 18 jmp     table(pc,d0.w)
        0x2C40, //         1C movea.l d0,a6
        0x303B, 0x0006, // 1E move.w  table(pc,d0.w),d0
        0x4EFB, 0x0002, // 22 jmp     table(pc,d0.w)
        0x0004, 0x000A, // 26 table
        0x4EAE, 0xFF3A, // 2A jsr     -198(a6)
        0x4E75, //         2E
        0x4EAE, 0xFFC4, // 30 jsr     -60(a6)
        0x4E75,
    ];
    assert!(with_library("dos.library", &offsets, &[]).is_empty());

    let branches = [
        0x4A81, //         10 tst.l   d1
        0x6704, //         12 beq.s   $18
        0x4EFB, 0x0008, // 14 jmp     table(pc,d0.w)
        0x2C40, //         18 movea.l d0,a6
        0x4EFB, 0x0002, // 1A jmp     table(pc,d0.w)
        0x6002, 0x6006, // 1E table
        0x4EAE, 0xFF3A, // 22 jsr     -198(a6)
        0x4E75, //         26
        0x4EAE, 0xFFC4, // 28 jsr     -60(a6)
        0x4E75,
    ];
    assert!(with_library("dos.library", &branches, &[]).is_empty());
}

#[test]
fn device_opened_by_name() {
    let words = [
        0x2C78, 0x0004, //         00 movea.l 4.w,a6
        0x41F9, 0x0000, 0x0000, // 04 lea     name,a0
        0x43F9, 0x0000, 0x0000, // 0A lea     request,a1
        0x4EAE, 0xFE44, //         10 jsr     OpenDevice(a6)
        0x2C79, 0x0000, 0x0014, // 14 movea.l request+20,a6
        0x4EAE, 0xFFC4, //         1A jsr     -60(a6)
        0x4E75,
    ];
    let first = TestHunk {
        relocations: &[(1, 6), (2, 0xC), (2, 0x16)],
        ..code(&words)
    };
    let request = TestHunk {
        kind: BSS,
        alloc: Some(10),
        ..Default::default()
    };
    assert_eq!(
        comments(&[first, data(b"timer.device\0\0\0\0"), request]),
        ["_LVOOpenDevice", "_LVOReadEClock"]
    );
}

#[test]
fn hardware_and_structures() {
    let words = [
        0x33FC, 0x7FFF, 0x00DF, 0xF09A, // move.w #$7FFF,$DFF09A
        0x4BF9, 0x00DF, 0xF000, //         lea    $DFF000,a5
        0x3B7C, 0x0020, 0x0096, //         move.w #$20,$96(a5)
        0x0839, 0x0006, 0x00BF, 0xE001, // btst   #6,$BFE001
        0x2C78, 0x0004, //                 movea.l 4.w,a6
        0x206E, 0x0114, //                 movea.l 276(a6),a0
        0x4E75, 0x4E71,
    ];
    assert_eq!(
        comments(&[code(&words)]),
        ["INTENA", "custom chips", "DMACON", "CIAAPRA", "ThisTask"]
    );
}

#[test]
fn functions_list_their_callers() {
    let first = TestHunk {
        relocations: &[(1, 4), (1, 10)],
        ..code(&[
            0x6110, //       00 bsr.s $12
            0x4EB9, 0, 0, // 02 jsr   other
            0x4879, 0, 0,      // 08 pea   other
            0x6102, //       0E bsr.s $12
            0x4E75, //       10 rts
            0x4E75, //       12 rts
        ])
    };
    let listing = listing(&[first, code(&[0x4E75, 0x4E71])], false);
    let headers: Vec<_> = listing
        .iter()
        .filter(|line| line.starts_with("; Program") || line.starts_with("; Function"))
        .collect();
    assert_eq!(
        headers,
        [
            "; Program entry",
            "; Function, called from 00000000, 0000000E",
            "; Function, address taken, called from hunk 0 00000002",
        ]
    );
}

#[test]
fn entries_lead_to_code() {
    // Nothing refers to the code in the data hunk
    let hunks = [code(&[0x4E75, 0x4E71]), {
        let mut hunk = code(&[0xFFFF, 0x4EAE, 0xFFE2, 0x4E75]);
        hunk.kind = common::DATA;
        hunk
    }];
    let file = parse_hunk_file(&build(&hunks)).unwrap();
    let at = |offset| HunkAddress { hunk: 1, offset };
    let mut options = ListingOptions::default();
    let kinds = |options: &ListingOptions| {
        let result = disassemble(&file, options, Some(&LvoResolver));
        let rows = &result.hunks[1].rows;
        let kinds: Vec<_> = rows.iter().map(|row| (row.offset, row.kind)).collect();
        let unnamed = rows.iter().filter(|row| row.unnamed_call).count();
        (kinds, unnamed, result.failed_entries)
    };
    let data = vec![(0, RowKind::Data), (4, RowKind::Data)];
    assert_eq!(kinds(&options), (data, 0, vec![]));

    options.entries = vec![at(2), at(0), at(100)];
    let found = vec![
        (0, RowKind::Data),
        (2, RowKind::Instruction),
        (6, RowKind::Instruction),
    ];
    assert_eq!(kinds(&options), (found, 1, vec![at(0), at(100)]));
}

#[test]
fn entries_far_outside_the_hunk_fail() {
    let file = parse_hunk_file(&build(&[code(&[0x4E75, 0x4E71])])).unwrap();
    let entries = [4, 0x7FFF_FFFE, 0xFFFF_FFFC, 0xFFFF_FFFE, 0xFFFF_FFFF];
    let options = ListingOptions {
        entries: entries.map(|offset| HunkAddress { hunk: 0, offset }).into(),
        ..Default::default()
    };
    let result = disassemble(&file, &options, None);
    assert_eq!(result.failed_entries, options.entries);
}

#[test]
fn wrong_entry_does_not_hide_the_program() {
    // Offset 2 is inside the first instruction, and also decodes
    let words = [0x2C78, 0x0004, 0x4EAE, 0xFFE2, 0x4E75, 0x4E71];
    let file = parse_hunk_file(&build(&[code(&words)])).unwrap();
    let list = |entries: Vec<HunkAddress>| {
        let options = ListingOptions {
            entries,
            ..Default::default()
        };
        let result = disassemble(&file, &options, Some(&LvoResolver));
        let lines = result.lines(&file, &options).into_iter();
        let lines: Vec<_> = lines.map(|line| line.text).collect();
        (lines, result.failed_entries)
    };
    let wrong = HunkAddress { hunk: 0, offset: 2 };
    let (lines, failed) = list(vec![wrong]);
    assert_eq!(failed, [wrong]);
    assert_eq!(lines, list(vec![]).0);
}

#[test]
fn entry_keeps_library_names_in_the_functions_it_calls() {
    let words = [
        0x49F9, 0, 0, //      00 lea     variables,a4
        0x2C78, 0x0004, //    06 movea.l 4.w,a6
        0x43FA, 0x0020, //    0A lea     name(pc),a1
        0x4EAE, 0xFDD8, //    0E jsr     OpenLibrary(a6)
        0x2940, 0x0008, //    12 move.l  d0,8(a4)
        0x610A, //            16 bsr.s   $22
        0x6106, //            18 bsr.s   $20
        0x4E75, //            1A rts
        0x6104, 0x4E75, //    1C callback: bsr.s $22; rts
        0x4E75, //            20 rts
        0x2C6C, 0x0008, //    22 movea.l 8(a4),a6
        0x4EEE, 0xFFC4, //    26 jmp     -60(a6)
        0x4E71, //            2A
    ];
    let mut words = words.to_vec();
    words.extend(text("dos.library\0"));
    let first = TestHunk {
        relocations: &[(1, 2)],
        ..code(&words)
    };
    let variables = TestHunk {
        kind: BSS,
        alloc: Some(4),
        ..Default::default()
    };
    let file = parse_hunk_file(&build(&[first, variables])).unwrap();
    let options = ListingOptions {
        entries: vec![HunkAddress {
            hunk: 0,
            offset: 0x1C,
        }],
        ..Default::default()
    };
    let result = disassemble(&file, &options, Some(&LvoResolver));
    let comments = result.hunks[0].rows.iter().flat_map(|row| &row.comments);
    let comments: Vec<_> = comments.collect();
    assert_eq!(comments, ["_LVOOpenLibrary", "_LVOOutput"]);
}

#[test]
fn every_byte_is_listed_once_in_random_programs() {
    // xorshift, so that failures can be repeated
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = |limit: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u32 % limit
    };
    const OPCODES: [u16; 24] = [
        0x4E71, 0x4E75, 0x6100, 0x6700, 0x6000, 0x4EBA, 0x4EFB, 0x303B, 0x41FA, 0x43FA, 0x2C78,
        0x4EAE, 0x4E55, 0x4E5D, 0x48E7, 0x4CDF, 0x2F0E, 0x2C5F, 0x4EB9, 0x2C6C, 0x0C40, 0x6200,
        0xD0FB, 0x4ED0,
    ];
    const SIZE: u32 = 192;
    for _ in 0..3000 {
        let words: Vec<u16> = (0..SIZE / 2)
            .map(|_| match random(3) {
                0 => random(SIZE / 2) as u16 * 2,
                1 => [4, 2, 6, 0xFDD8, 0xFFE2, 0xFFF0][random(6) as usize],
                _ => OPCODES[random(OPCODES.len() as u32) as usize],
            })
            .collect();
        let sites: Vec<_> = (0..random(6))
            .map(|_| (random(2), random(SIZE / 2 - 2) * 2))
            .collect();
        let first = TestHunk {
            relocations: &sites,
            ..code(&words)
        };
        let listing = listing(&[first, code(&words)], true);
        for hunk in listing.split(|line| line.contains("SECTION")).skip(1) {
            let rows: Vec<(u32, &str)> = hunk
                .iter()
                .filter_map(|line| {
                    Some((u32::from_str_radix(line.get(..8)?, 16).ok()?, &line[10..]))
                })
                .collect();
            let ends = rows.iter().skip(1).map(|row| row.0).chain([SIZE]);
            for (&(start, line), end) in rows.iter().zip(ends) {
                let hex = line.split(' ').next().unwrap();
                assert!(start < end, "{hunk:#?}");
                // Text and fills are printed without their hex
                assert!(
                    hex.is_empty() || hex.len() as u32 == 2 * (end - start),
                    "{start:08X} {line} ends before {end:08X} in {hunk:#?}"
                );
            }
            assert_eq!(rows[0].0, 0);
        }
    }
}

#[test]
fn addresses_near_the_end_of_32_bits() {
    // movea.l #start+$7FFFFFFF,a0; adda.l #distance,a0; move.l (a0),d0; rts
    for distance in 0x7FF8..=0x7FFFu16 {
        let words = [
            0x207C,
            0x7FFF,
            0xFFFF,
            0xD1FC,
            0x7FFF,
            0x8000 | distance,
            0x2010,
            0x4E75,
        ];
        let lines = lines(&[TestHunk {
            relocations: &[(0, 2)],
            ..code(&words)
        }]);
        assert!(lines.contains(&"move.l (a0),d0".to_string()), "{lines:?}");
    }
}

/// A relocation in one operand says nothing about the other.
#[test]
fn destination_beside_a_relocated_source() {
    let words = [
        0x4BF9, 0x00DF, 0xF000, // 00 lea    $DFF000,a5
        0x2B7C, 0x0000, 0x0010, 0x0080, // 06 move.l #copper,(128,a5)
        0x4E75, //                 0E rts
        0xFFFF, 0xFFFE, //         10
    ];
    let relocated = TestHunk {
        relocations: &[(0, 8)],
        ..code(&words)
    };
    assert_eq!(comments(&[relocated]), ["custom chips", "COP1LCH"]);

    // The name of a library in a local variable
    let mut words = vec![
        0x4E55, 0xFFF8, // 00 link    a5,#-8
        0x2B7C, 0x0000, 0x0020, 0xFFFC, // 04 move.l #name,(-4,a5)
        0x226D, 0xFFFC, // 0C movea.l (-4,a5),a1
        0x2C78, 0x0004, // 10 movea.l 4.w,a6
        0x4EAE, 0xFDD8, // 14 jsr     -552(a6)
        0x2C40, //         18 movea.l d0,a6
        0x4EAE, 0xFFE2, // 1A jsr     -30(a6)
        0x4E75, //         1E rts
    ];
    words.extend(text("dos.library\0"));
    let local = TestHunk {
        relocations: &[(0, 6)],
        ..code(&words)
    };
    assert_eq!(comments(&[local]), ["_LVOOpenLibrary", "_LVOOpen"]);
}

/// Open the library whose name is in the variable at -16(a5), after `store` has
/// written near it. `store` takes up six bytes.
fn library_after(store: [u16; 3]) -> Vec<String> {
    let mut words = vec![
        0x4E55, 0xFF00, // 00 link    a5,#-256
        0x41FA, 0x0022, // 04 lea     name(pc),a0
        0x2B48, 0xFFF0, // 08 move.l  a0,(-16,a5)
    ];
    words.extend(store); // 0C
    words.extend([
        0x226D, 0xFFF0, // 12 movea.l (-16,a5),a1
        0x2C78, 0x0004, // 16 movea.l 4.w,a6
        0x4EAE, 0xFDD8, // 1A jsr     -552(a6)
        0x2C40, //         1E movea.l d0,a6
        0x4EAE, 0xFFE2, // 20 jsr     -30(a6)
        0x4E5D, 0x4E75, // 24 unlk    a5; rts
    ]);
    words.extend(text("dos.library\0"));
    comments(&[code(&words)])
}

#[test]
fn coprocessors_overwrite_variables() {
    let known = ["_LVOOpenLibrary", "_LVOOpen"];
    let unknown = ["_LVOOpenLibrary"];
    // fmovem.x fp0-fp2,(d,a5) writes 36 bytes, and fp0-fp1 24
    assert_eq!(library_after([0xF22D, 0xF0E0, 0xFFD0]), unknown);
    assert_eq!(library_after([0xF22D, 0xF0C0, 0xFFD0]), known);
    // fmovem.x d0,(-104,a5) writes up to 96, and fmove.x fp0,(-24,a5) 12
    assert_eq!(library_after([0xF22D, 0xF800, 0xFF98]), unknown);
    assert_eq!(library_after([0xF22D, 0x6800, 0xFFE8]), unknown);
    assert_eq!(library_after([0xF22D, 0x6800, 0xFFE4]), known);
    // fsave (-200,a5); nop
    assert_eq!(library_after([0xF32D, 0xFF38, 0x4E71]), unknown);
}

/// A variable in memory that the program reserves, next to one that an FPU
/// instruction writes.
#[test]
fn coprocessors_overwrite_memory() {
    let calls = |target: u16| {
        let mut words = vec![
            0x43FA, 0x0026, // 00 lea     name(pc),a1
            0x23C9, 0x0000, 0x000C, // 04 move.l  a1,variable
            0xF239, 0x7400, 0x0000, target, // 0A fmove.d fp0,target
            0x2279, 0x0000, 0x000C, // 12 movea.l variable,a1
            0x2C78, 0x0004, // 18 movea.l 4.w,a6
            0x4EAE, 0xFDD8, // 1C jsr     -552(a6)
            0x2C40, //         20 movea.l d0,a6
            0x4EAE, 0xFFE2, // 22 jsr     -30(a6)
            0x4E75, //         26 rts
        ];
        words.extend(text("dos.library\0"));
        let bss = TestHunk {
            kind: BSS,
            alloc: Some(16),
            ..Default::default()
        };
        let program = TestHunk {
            relocations: &[(1, 6), (1, 14), (1, 20)],
            ..code(&words)
        };
        comments(&[program, bss])
    };
    // 8 bytes from 4 end before the variable at 12, and 8 bytes from 8 do not
    assert_eq!(calls(4), ["_LVOOpenLibrary", "_LVOOpen"]);
    assert_eq!(calls(8), ["_LVOOpenLibrary"]);
    assert_eq!(calls(16), ["_LVOOpenLibrary", "_LVOOpen"]);
}
