//! Compares whole listings with the text files in `tests/snapshots/`.
//!
//! The programs are assembled by hand below, so the fixtures have source we
//! can read. After an intended change, run
//! `UPDATE_SNAPSHOTS=1 cargo test --test snapshots` and review the diff.

use dis68k::{generate_listing, parse_hunk_file, ListingOptions, LvoResolver, SymbolResolver};
use std::path::{Path, PathBuf};

fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_be_bytes()).collect()
}

/// Longwords mixed with raw bytes, as a hunk file is laid out.
fn hunk_file(parts: &[(&[u32], &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (longs, bytes) in parts {
        out.extend(longs.iter().flat_map(|l| l.to_be_bytes()));
        out.extend_from_slice(bytes);
        assert_eq!(out.len() % 4, 0, "hunk contents must fill whole longwords");
    }
    out
}

/// One code hunk that opens dos.library.
fn startup() -> Vec<u8> {
    let mut code = words(&[
        0x2C78, 0x0004, // 00        movea.l 4.w,a6
        0x43FA, 0x0016, // 04        lea     dosName(pc),a1
        0x7000, //         08        moveq   #0,d0
        0x4EAE, 0xFDD8, // 0A        jsr     _LVOOpenLibrary(a6)
        0x2640, //         0E        movea.l d0,a3
        0x4A80, //         10        tst.l   d0
        0x6700, 0x0004, // 12        beq.w   fail
        0x4E75, //         16        rts
        0x70FF, //         18 fail:  moveq   #-1,d0
        0x4E75, //         1A        rts
    ]);
    code.extend(b"dos.library\0"); // 1C dosName
    hunk_file(&[
        (&[0x3F3, 0, 1, 0, 0, 10, 0x3E9, 10], &code),
        (&[0x3F2], &[]),
    ])
}

/// Named code, chip data and BSS hunks with relocations and symbols.
fn sample() -> Vec<u8> {
    let code = words(&[
        0x2C78, 0x0004, //         00 _main: movea.l 4.w,a6
        0x43F9, 0x0000, 0x0000, // 04        lea     dosName,a1
        0x4EAE, 0xFE68, //         0A        jsr     _LVOOldOpenLibrary(a6)
        0x23C0, 0x0000, 0x0000, // 0E        move.l  d0,dosBase
        0x6700, 0x000E, //         14        beq.w   _exit
        0x2C40, //                 18        movea.l d0,a6
        0x4EAE, 0xFFC4, //         1A        jsr     _LVOOutput(a6)
        0x51C8, 0xFFFE, //         1E wait:  dbf     d0,wait
        0x7000, //                 22        moveq   #0,d0
        0x4E75, //                 24 _exit: rts
        0x4E71, //                 26        nop
    ]);
    let mut data = b"dos.library\0".to_vec(); // 00 dosName
    data.extend(words(&[0x0180, 0x0FFF])); //    0C copper move: white background
    data.extend(b"topaz.font\0"); //             10 odd length, so the next byte
    data.push(8); //                             1B is data, not padding
    data.extend([0; 4]); //                      1C dc.l _main

    let (main, exit) = (*b"_main\0\0\0", *b"_exit\0\0\0");
    hunk_file(&[
        // Header: three hunks, the second in chip memory
        (&[0x3F3, 0, 3, 0, 2, 10, 0x4000_0008, 4], &[]),
        (&[0x3E8, 1], b"text"),
        (&[0x3E9, 10], &code),
        // Offset 6 -> hunk 1, offset $10 -> hunk 2
        (&[0x3EC, 1, 1, 0x06, 1, 2, 0x10, 0], &[]),
        (&[0x3F0, 2], &main),
        (&[0x00, 2], &exit),
        (&[0x24, 0, 0x3F2], &[]),
        (&[0x3EA, 8], &data),
        (&[0x3EC, 1, 0, 0x1C, 0, 0x3F2], &[]),
        (&[0x3EB, 4, 0x3F2], &[]),
    ])
}

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

/// Compare with a stored file, or rewrite it when UPDATE_SNAPSHOTS is set.
fn check(relative: &str, actual: &[u8]) {
    let path = repo_path(relative);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let stored = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    if stored == actual {
        return;
    }
    let (stored, actual) = (
        String::from_utf8_lossy(&stored),
        String::from_utf8_lossy(actual),
    );
    let changed = stored.lines().zip(actual.lines()).find(|(a, b)| a != b);
    panic!("{relative} differs (UPDATE_SNAPSHOTS=1 rewrites it); first change: {changed:#?}");
}

fn listing(file: &[u8], symbols: bool) -> String {
    let hunk_file = parse_hunk_file(file).unwrap();
    assert!(hunk_file.warnings.is_empty(), "{:?}", hunk_file.warnings);
    let options = ListingOptions {
        symbols,
        ..Default::default()
    };
    let exec = LvoResolver::new("exec");
    let resolver = symbols.then_some(&exec as &dyn SymbolResolver);
    generate_listing(&hunk_file, &options, resolver)
        .iter()
        .map(|line| format!("{}\n", line.text))
        .collect()
}

#[test]
fn startup_listing() {
    let file = startup();
    check("tests/fixtures/test_startup.exe", &file);
    check(
        "tests/snapshots/startup.txt",
        listing(&file, true).as_bytes(),
    );
}

#[test]
fn sample_listing() {
    let file = sample();
    check("tests/fixtures/test_sample.exe", &file);
    check(
        "tests/snapshots/sample.txt",
        listing(&file, true).as_bytes(),
    );
    check(
        "tests/snapshots/sample_no_symbols.txt",
        listing(&file, false).as_bytes(),
    );
}

#[test]
fn odd_string_padding() {
    // "abcd\0" is five bytes, so a sixth completes the word
    let data_lines = |pad: u8| {
        let data = [b'a', b'b', b'c', b'd', 0, pad, 1, 2];
        let file = hunk_file(&[(&[0x3F3, 0, 1, 0, 0, 2, 0x3EA, 2], &data), (&[0x3F2], &[])]);
        let text = listing(&file, false);
        text.lines()
            .filter_map(|line| Some(line.split_once("dc.")?.1.replace(' ', "")))
            .collect::<Vec<_>>()
    };
    assert_eq!(data_lines(0), ["b\"abcd\",0,0", "b$01", "b$02"]);
    assert_eq!(data_lines(9), ["b\"abcd\",0", "b$09", "b$01", "b$02"]);
}
