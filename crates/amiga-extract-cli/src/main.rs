use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use amiga_extract::{convert_files, guess_pictures, ConversionKind, Disk, EntryKind, Source};
use clap::Parser;

mod paths;

use paths::PathAllocator;

/// The directory for files as they are on the disk.
const ORIGINALS: &str = "files";
const CONVERTED: &str = "converted";
const GUESSED: &str = "guessed";
/// Says how each picture in [`GUESSED`] was drawn.
const GUESSES: &str = "guessed.txt";

/// Extracts files from Amiga disk images
#[derive(Parser)]
#[command(name = "amiga-extract", version, about)]
struct Cli {
    /// Disk images to read, in ADF, extended ADF or IPF format
    ///
    /// With --convert, give all the disks of a program together and those of
    /// other programs separately. Pictures can need a palette from another
    /// disk.
    #[arg(required = true, value_name = "IMAGE")]
    images: Vec<PathBuf>,

    /// Where to put the files. Each image gets a directory of its own there
    #[arg(short, long, value_name = "DIR", default_value = "extracted")]
    output: PathBuf,

    /// Also convert pictures to PNG, and sounds and music to WAV
    ///
    /// Compressed files that are neither are decompressed. The results go in
    /// a directory called "converted", next to the originals in "files".
    #[arg(short, long)]
    convert: bool,

    /// Also look for pictures in files of unknown formats
    ///
    /// Many games store pictures without saying how. This works out the size
    /// and the palette from the pixels, so the results can be wrong. They go in
    /// a directory called "guessed", and "guessed.txt" says how each was drawn.
    #[arg(short, long)]
    guess: bool,

    /// List the files on each disk, and write nothing
    #[arg(short, long, conflicts_with_all = ["output", "convert", "guess", "force"])]
    list: bool,

    /// Write into directories that already have files in them
    #[arg(short, long)]
    force: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut directories = PathAllocator::new();
    let mut ok = true;
    let mut fail = |image: &Path, message: String| {
        eprintln!("Error: {}: {message}", image.display());
        ok = false;
    };
    // Carry on with the other disks of the set if there is an error.
    let mut disks = Vec::new();
    for image in &cli.images {
        match read(image) {
            Ok(disk) => disks.push((image, disk)),
            Err(message) => fail(image, message),
        }
    }
    let files: Vec<_> = disks.iter().map(|(_, disk)| name_files(disk)).collect();
    for (index, (image, disk)) in disks.iter().enumerate() {
        let result = if cli.list {
            Ok(list(image, disk))
        } else {
            process(&cli, image, disk, &files, index, &mut directories)
        };
        if let Err(message) = result.and_then(|report| print_to_stdout(&report)) {
            fail(image, message);
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn read(image: &Path) -> Result<Disk, String> {
    let data = fs::read(image).map_err(|e| e.to_string())?;
    let disk = amiga_extract::read_disk(&data).map_err(|e| e.to_string())?;
    warn(image, &disk.warnings);
    Ok(disk)
}

/// A file of a disk, with the path to write it to.
struct NamedFile<'a> {
    path: String,
    data: &'a [u8],
}

impl NamedFile<'_> {
    fn source(&self) -> Source<'_> {
        Source {
            path: &self.path,
            data: self.data,
        }
    }
}

fn name_files(disk: &Disk) -> Vec<NamedFile<'_>> {
    let mut paths = PathAllocator::new();
    let mut files = Vec::new();
    for entry in &disk.entries {
        if let EntryKind::File(data) = &entry.kind {
            let path = paths::with_slashes(&paths.allocate(&entry.path));
            files.push(NamedFile { path, data });
        }
    }
    files
}

/// Extract the disk with this index, and return what to tell the user about
/// it. `files` has the files of every disk.
fn process(
    cli: &Cli,
    image: &Path,
    disk: &Disk,
    files: &[Vec<NamedFile>],
    index: usize,
    directories: &mut PathAllocator,
) -> Result<String, String> {
    let name = image.file_stem().unwrap_or_default().to_string_lossy();
    let directory = cli.output.join(directories.allocate(&name));
    let in_use = fs::read_dir(&directory).is_ok_and(|mut entries| entries.next().is_some());
    if in_use && !cli.force {
        return Err(format!(
            "'{}' already has files in it. Use --force to write there anyway",
            directory.display()
        ));
    }
    extract(cli, image, disk, files, index, &directory)
        .map_err(|(path, e)| format!("writing '{}': {e}", path.display()))
}

fn extract(
    cli: &Cli,
    image: &Path,
    disk: &Disk,
    files: &[Vec<NamedFile>],
    index: usize,
    directory: &Path,
) -> Result<String, (PathBuf, io::Error)> {
    let originals = directory.join(ORIGINALS);
    create_directory(&originals)?;
    for entry in &disk.entries {
        if let EntryKind::Directory = entry.kind {
            create_directory(&originals.join(paths::sanitize(&entry.path)))?;
        }
    }
    for file in &files[index] {
        write_file(&originals.join(&file.path), file.data)?;
    }
    let mut report = format!(
        "{}: {} disk \"{}\", {} in {}\n",
        image.display(),
        disk.format,
        printable(&disk.label),
        count(files[index].len(), "file"),
        directory.display()
    );

    // Name the results after the files just written, not the names on the disk,
    // so that it is clear which belong together.
    let sources: Vec<_> = files[index].iter().map(NamedFile::source).collect();
    let others: Vec<_> = (files.iter().enumerate())
        .filter(|&(other, _)| other != index)
        .flat_map(|(_, files)| files.iter().map(NamedFile::source))
        .collect();
    if cli.convert {
        let conversion = convert_files(&sources, &others);
        warn(image, &conversion.warnings);
        let converted = directory.join(CONVERTED);
        let mut paths = PathAllocator::new();
        for output in &conversion.outputs {
            write_file(&converted.join(paths.allocate(&output.path)), &output.data)?;
        }
        let of_kind = |kind| {
            let outputs = conversion.outputs.iter();
            outputs.filter(|output| output.kind == kind).count()
        };
        let _ = writeln!(
            report,
            "  converted {}, {}, {} and {}, and decompressed {}",
            count(of_kind(ConversionKind::Picture), "picture"),
            count(of_kind(ConversionKind::Animation), "animation"),
            count(of_kind(ConversionKind::Sound), "sound"),
            count(of_kind(ConversionKind::Music), "song"),
            count(of_kind(ConversionKind::Unpacked), "other file"),
        );
    }
    if cli.guess {
        let guesses = guess_pictures(&sources, &others);
        let mut paths = PathAllocator::new();
        let mut descriptions = String::new();
        for guess in &guesses {
            let path = paths.allocate(&guess.path);
            write_file(&directory.join(GUESSED).join(&path), &guess.data)?;
            let _ = writeln!(
                descriptions,
                "{}: {}, {}",
                paths::with_slashes(&path),
                guess.source,
                guess.description
            );
        }
        if !guesses.is_empty() {
            write_file(&directory.join(GUESSES), descriptions.as_bytes())?;
        }
        let _ = writeln!(report, "  guessed {}", count(guesses.len(), "picture"));
    }
    Ok(report)
}

fn list(image: &Path, disk: &Disk) -> String {
    let mut text = format!(
        "{}: {} disk \"{}\"\n",
        image.display(),
        disk.format,
        printable(&disk.label)
    );
    for entry in &disk.entries {
        let path = printable(&entry.path);
        let _ = match &entry.kind {
            EntryKind::File(data) => writeln!(text, "{:>9}  {path}", data.len()),
            EntryKind::Directory => writeln!(text, "{:>9}  {path}/", ""),
        };
    }
    text
}

fn count(number: usize, noun: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {noun}{plural}")
}

/// Names come from the disk, so they could hold terminal control codes.
fn printable(text: &str) -> String {
    text.replace(char::is_control, "?")
}

fn warn(image: &Path, warnings: &[String]) {
    for warning in warnings {
        eprintln!("Warning: {}: {}", image.display(), printable(warning));
    }
}

fn create_directory(path: &Path) -> Result<(), (PathBuf, io::Error)> {
    fs::create_dir_all(path).map_err(|e| (path.to_path_buf(), e))
}

fn write_file(path: &Path, data: &[u8]) -> Result<(), (PathBuf, io::Error)> {
    if let Some(parent) = path.parent() {
        create_directory(parent)?;
    }
    fs::write(path, data).map_err(|e| (path.to_path_buf(), e))
}

/// Write to stdout, stopping quietly if the reader has gone away.
fn print_to_stdout(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    let result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush());
    match result {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(format!("writing output: {e}")),
        _ => Ok(()),
    }
}
