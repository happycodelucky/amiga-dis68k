//! Runs the `amiga-extract` program on disks made for the tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../../amiga-extract/tests/common/mod.rs"]
mod common;

/// An empty directory that only one test uses.
fn directory(test: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn extract(directory: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_amiga-extract"))
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    Run {
        ok: output.status.success(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn extracts_and_converts() {
    let directory = directory("extracts_and_converts");
    fs::write(
        directory.join("one.adf"),
        common::example_volume(false).adf(),
    )
    .unwrap();
    let run = extract(&directory, &["--convert", "one.adf"]);
    assert!(run.ok, "{}", run.stderr);
    assert!(run
        .stdout
        .contains("AmigaDOS (OFS) disk \"Example\", 5 files"));
    assert!(run
        .stdout
        .contains("converted 2 pictures, 0 animations, 0 sounds and 0 songs"));

    let disk = directory.join("extracted/one");
    assert_eq!(fs::read(disk.join("files/readme")).unwrap(), b"hello");
    assert_eq!(
        fs::read(disk.join("files/art/big")).unwrap(),
        common::big_file()
    );
    assert!(disk.join("files/art/empty").is_dir());

    // Two names that differ only in case are both kept, on any system, and
    // the converted files have the same names as the originals.
    let names = |path: &str| {
        let mut names: Vec<_> = fs::read_dir(disk.join(path))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.to_lowercase().starts_with("dot"))
            .collect();
        names.sort_by_key(|name| name.len());
        names
            .iter()
            .map(|name| name.to_lowercase())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("files/art"), ["dot.iff", "dot~2.iff"]);
    assert_eq!(names("converted/art"), ["dot.png", "dot~2.png"]);
}

#[test]
fn finds_palettes_on_other_disks() {
    let directory = directory("finds_palettes_on_other_disks");
    let mut tiles = common::Volume::new("Tiles", true);
    tiles.file(None, "a.blk", &[0; 128]);
    let mut palette = common::Volume::new("Palette", true);
    palette.file(None, "a.pal", &[0; 32]);
    fs::write(directory.join("1.adf"), tiles.adf()).unwrap();
    fs::write(directory.join("2.adf"), palette.adf()).unwrap();

    let run = extract(&directory, &["-c", "-o", "alone", "1.adf"]);
    assert!(run.ok);
    assert_eq!(
        run.stderr,
        "Warning: 1.adf: a.blk: no palette for these tiles\n"
    );
    // The palette is on a disk that comes later.
    let run = extract(&directory, &["-c", "-o", "both", "1.adf", "2.adf"]);
    assert!(run.ok && run.stderr.is_empty(), "{}", run.stderr);
    assert!(directory.join("both/1/converted/a.png").exists());
    assert!(!directory.join("both/1/files/a.pal").exists());
    assert!(!directory.join("both/2/converted/a.png").exists());
}

/// Colours, and then a picture of stripes and squares in 16 of them, 320 pixels
/// wide and 64 high.
fn headerless_picture() -> Vec<u8> {
    let mut data: Vec<u8> = (0..16u16).flat_map(u16::to_be_bytes).collect();
    for y in 0..64 {
        for plane in 0..4 {
            data.extend((0..40).map(|x| {
                let colour = if y < 20 { x / 3 } else { x / 5 * 7 + y / 9 * 5 };
                if colour >> plane & 1 == 1 {
                    0xFF
                } else {
                    0
                }
            }));
        }
    }
    data
}

#[test]
fn guesses_pictures_if_told_to() {
    let directory = directory("guesses_pictures_if_told_to");
    let mut disk = common::Volume::new("Game", false);
    disk.file(None, "title.bin", &headerless_picture());
    fs::write(directory.join("game.adf"), disk.adf()).unwrap();
    let run = extract(&directory, &["--convert", "-o", "plain", "game.adf"]);
    assert!(run.ok, "{}", run.stderr);
    assert!(!run.stdout.contains("guessed"));
    assert!(!directory.join("plain/game/guessed").exists());

    let run = extract(&directory, &["--guess", "-o", "guess", "game.adf"]);
    assert!(run.ok, "{}", run.stderr);
    assert!(run.stdout.contains("guessed 1 picture\n"), "{}", run.stdout);
    let picture = fs::read(directory.join("guess/game/guessed/title.png")).unwrap();
    assert!(picture.starts_with(b"\x89PNG"));
    let text = fs::read_to_string(directory.join("guess/game/guessed.txt")).unwrap();
    assert_eq!(
        text,
        "title.png: title.bin, 320x64, 4 planes line by line, colours in the file\n"
    );
}

#[test]
fn continues_after_a_bad_image() {
    let directory = directory("continues_after_a_bad_image");
    fs::write(directory.join("bad.adf"), b"hello").unwrap();
    fs::write(
        directory.join("good.adf"),
        common::example_volume(true).adf(),
    )
    .unwrap();
    let run = extract(&directory, &["-o", "out", "bad.adf", "good.adf"]);
    assert!(!run.ok);
    assert_eq!(run.stderr, "Error: bad.adf: not an ADF or IPF disk image\n");
    assert!(directory.join("out/good/files/readme").exists());
    assert!(!directory.join("out/good/converted").exists());
    assert!(!directory.join("out/bad").exists());
}

#[test]
fn does_not_write_over_files_unless_told_to() {
    let directory = directory("does_not_write_over_files");
    fs::write(directory.join("a.adf"), common::example_volume(true).adf()).unwrap();
    assert!(extract(&directory, &["a.adf"]).ok);
    let readme = directory.join("extracted/a/files/readme");
    fs::write(&readme, b"changed").unwrap();

    let run = extract(&directory, &["a.adf"]);
    assert!(!run.ok && run.stderr.contains("--force"), "{}", run.stderr);
    assert_eq!(fs::read(&readme).unwrap(), b"changed");
    assert!(extract(&directory, &["--force", "a.adf"]).ok);
    assert_eq!(fs::read(&readme).unwrap(), b"hello");
}

#[test]
fn lists_without_writing() {
    let directory = directory("lists_without_writing");
    fs::write(directory.join("a.adf"), common::example_volume(true).adf()).unwrap();
    let run = extract(&directory, &["--list", "a.adf"]);
    assert!(run.ok, "{}", run.stderr);
    let mut lines: Vec<_> = run.stdout.lines().collect();
    assert_eq!(lines.remove(0), "a.adf: AmigaDOS (FFS) disk \"Example\"");
    assert_eq!(lines.len(), 7);
    assert!(lines.contains(&"    80000  art/big"));
    assert!(lines.contains(&"           art/empty/"));
    assert!(!directory.join("extracted").exists());
}
