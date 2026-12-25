//! Runs the `dis68k` program on the fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn dis68k(fixture: &str, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_dis68k"))
        .args(args)
        .arg(repository("tests/fixtures").join(fixture))
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    Run {
        ok: output.status.success(),
        stdout: text(output.stdout),
        stderr: text(output.stderr),
    }
}

/// The lines after the header of the last section.
fn body(run: &Run) -> Vec<&str> {
    assert!(run.ok, "{}", run.stderr);
    let (_, body) = run.stdout.rsplit_once("────\n").unwrap();
    body.lines().map(str::trim_end).collect()
}

/// Write a file that only one test uses.
fn temporary(name: &str, contents: &str) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, contents).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn json_matches_snapshot() {
    let path = repository("tests/snapshots/sample.json");
    let run = dis68k("test_sample.exe", &["--json"]);
    assert!(run.ok, "{}", run.stderr);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, &run.stdout).unwrap();
    }
    let expected = std::fs::read_to_string(&path).unwrap();
    assert_eq!(run.stdout, expected.replace("\r\n", "\n"));
}

#[test]
fn json_structure_has_no_rows() {
    let run = dis68k("test_sample.exe", &["--json", "--hunk-info"]);
    assert!(run.stdout.contains(r#""type":"bss""#), "{}", run.stdout);
    assert!(!run.stdout.contains("rows"), "{}", run.stdout);
}

#[test]
fn range_limits_the_listing() {
    let args = ["--no-line-numbers", "--range", "16-1C"];
    let run = dis68k("test_startup.exe", &args);
    assert_eq!(
        body(&run),
        [
            "",
            "00000016  4E75                  rts",
            "loc_0018:",
            "00000018  70FF                  moveq    #-1,d0",
            "0000001A  4E75                  rts",
        ]
    );

    // Without a start, a range looks like an option
    for args in [["--range", "-4"], ["-r", "-4"]] {
        let run = dis68k("test_startup.exe", &args);
        assert_eq!(body(&run).len(), 3, "{args:?}: {}", run.stdout);
        assert!(body(&run)[2].contains("movea.l"), "{}", run.stdout);
    }

    let args = ["--no-line-numbers", "--range", "2:-"];
    let run = dis68k("test_sample.exe", &args);
    assert_eq!(run.stdout.matches("SECTION").count(), 1);
    assert_eq!(
        body(&run).last().unwrap().split_once("ds.b").unwrap().1,
        "     16"
    );
}

#[test]
fn names_cannot_control_the_terminal() {
    // rts and nop, with a hunk name and a symbol that clear the screen
    let name = u32::from_be_bytes(*b"\x1B[2J");
    let longs = [
        0x3F3,
        0,
        1,
        0,
        0,
        1, // header
        0x3E8,
        1,
        name, // HUNK_NAME
        0x3E9,
        1,
        0x4E75_4E71, // HUNK_CODE
        0x3F0,
        1,
        name,
        0,
        0, // HUNK_SYMBOL
        0x3F2,
    ];
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("escapes.exe");
    std::fs::write(&file, longs.map(u32::to_be_bytes).concat()).unwrap();
    let file = file.to_str().unwrap();
    for (args, count) in [(&[][..], 3), (&["--hunk-info", "-v"], 2), (&["--json"], 0)] {
        // An absolute path replaces that of the fixtures
        let run = dis68k(file, args);
        assert!(run.ok, "{}", run.stderr);
        let raw = |c: char| c.is_control() && c != '\n';
        assert!(!run.stdout.contains(raw), "{args:?}: {:?}", run.stdout);
        let escaped = run.stdout.matches(r"\u{1b}[2J").count();
        assert_eq!(escaped, count, "{args:?}: {}", run.stdout);
    }
}

#[test]
fn symbol_file_names_locations() {
    let names = temporary(
        "names.txt",
        "0018 fail ; the library did not open\n$1C library_name\n0A inside_1\nFFFF nowhere\n",
    );
    let args = ["--no-line-numbers", "--no-hex", "--symbols", &names];
    let run = dis68k("test_startup.exe", &args);
    let lines = body(&run);
    for line in [
        "fail:",
        "library_name:",
        "00000004  lea.l    (library_name,pc),a1",
        "00000012  beq      fail",
    ] {
        assert!(lines.contains(&line), "{line} in {lines:#?}");
    }
    assert!(run.stderr.contains("line 4: 0:FFFF is outside hunk 0"));

    let bad = temporary("bad_names.txt", "0018 two names\n");
    let run = dis68k("test_startup.exe", &["--symbols", &bad]);
    assert!(!run.ok && run.stdout.is_empty());
    assert!(run
        .stderr
        .contains("line 1: expected an address and a name"));
}

#[test]
fn entry_points_are_checked() {
    let run = dis68k("test_startup.exe", &["--entry", "1D"]);
    assert!(run.ok);
    assert_eq!(run.stderr, "Warning: no instruction starts at 0:001D\n");

    let run = dis68k("test_startup.exe", &["--entry", "7:0"]);
    assert!(!run.ok);
    assert_eq!(run.stderr, "Error: there is no hunk 7\n");

    let run = dis68k("test_startup.exe", &["--range", "100-"]);
    assert!(!run.ok);
    assert!(run.stderr.contains("0:0100 is outside hunk 0"));
}

#[test]
fn verbose_describes_the_result() {
    let run = dis68k("test_startup.exe", &["--verbose"]);
    assert_eq!(
        run.stderr,
        "Hunk 0: 28 bytes of code, 12 of text, 0 of other data, 0 not stored; 1 functions\n\
         Library calls: 1 named, 0 not named\n"
    );
    let plain = dis68k("test_startup.exe", &["--verbose", "--no-symbols"]);
    assert_eq!(
        plain.stderr,
        "Hunk 0: 28 bytes of code, 12 of text, 0 of other data, 0 not stored\n"
    );
    let quiet = dis68k("test_startup.exe", &[]);
    assert_eq!(quiet.stderr, "");
    assert_eq!(quiet.stdout, run.stdout);
}

/// Two units, each with one hunk: `one` calls `_two`, which `two` defines.
fn object_file(name: &str) -> String {
    let longs: [u32; 32] = [
        // HUNK_UNIT, HUNK_CODE: jsr _two, rts
        0x3E7,
        1,
        u32::from_be_bytes(*b"one\0"),
        0x3E9,
        2,
        0x4EB9_0000,
        0x0000_4E75,
        // HUNK_EXT: a reference, a symbol and an absolute value
        0x3EF,
        129 << 24 | 1,
        u32::from_be_bytes(*b"_two"),
        1,
        2,
        1 << 24 | 1,
        u32::from_be_bytes(*b"_one"),
        0,
        2 << 24 | 1,
        u32::from_be_bytes(*b"size"),
        -5i32 as u32,
        0,
        0x3F2,
        0x3E7,
        1,
        u32::from_be_bytes(*b"two\0"),
        0x3E9,
        1,
        0x4E71_4E75,
        0x3EF,
        1 << 24 | 1,
        u32::from_be_bytes(*b"_two"),
        0,
        0,
        0x3F2,
    ];
    let bytes: Vec<u8> = longs.iter().flat_map(|l| l.to_be_bytes()).collect();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn objects_are_listed_unit_by_unit() {
    let path = object_file("listed.o");
    let run = dis68k(&path, &["--no-hex"]);
    assert!(run.ok, "{}", run.stderr);
    let one = run.stdout.find("unit one").unwrap();
    let two = run.stdout.find("unit two").unwrap();
    assert!(one < two);
    assert!(run.stdout.contains("jsr      _two"), "{}", run.stdout);

    for unit in ["two", "1"] {
        let run = dis68k(&path, &["--unit", unit]);
        assert!(run.ok, "{}", run.stderr);
        assert!(!run.stdout.contains("unit one"));
        assert!(run.stdout.contains("unit two"));
    }
    let run = dis68k(&path, &["--unit", "2"]);
    assert!(!run.ok);
    assert!(run.stderr.contains("there is no unit '2'"));
}

#[test]
fn addresses_need_one_unit() {
    let path = object_file("addresses.o");
    let run = dis68k(&path, &["--range", "0-2"]);
    assert!(!run.ok);
    assert!(
        run.stderr.contains("--range needs --unit"),
        "{}",
        run.stderr
    );
    let run = dis68k(&path, &["--range", "0-2", "--unit", "two"]);
    assert!(run.ok, "{}", run.stderr);
    let run = dis68k("test_sample.exe", &["--unit", "0"]);
    assert!(!run.ok);
}

#[test]
fn object_structure_names_symbols() {
    let path = object_file("structure.o");
    let run = dis68k(&path, &["--hunk-info", "-v"]);
    assert!(run.ok, "{}", run.stderr);
    for expected in [
        "Amiga Object File",
        "Units: 2",
        "Unit 0: \"one\", hunks: 1",
        "_one  (exported)",
        "size = -5",
        "external symbols: 1",
    ] {
        assert!(run.stdout.contains(expected), "{}", run.stdout);
    }

    let run = dis68k(&path, &["--hunk-info", "--json", "--unit", "one"]);
    let expected = r#"{"units":[
{"name":"one","warnings":[],"hunks":[
{"index":0,"type":"code","memory":"ANY","name":null,"size":8,"stored_size":8,"has_debug_data":false,"symbols":[{"offset":0,"name":"_one","exported":true}],"relocations":[],"absolute_symbols":[{"name":"size","value":-5}],"external_references":[{"name":"_two","kind":"absolute","width":4,"common_size":null,"offsets":[2]}]}
]}
]}
"#;
    assert_eq!(run.stdout, expected);
}
