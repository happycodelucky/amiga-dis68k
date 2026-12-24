use std::fmt::Write as _;
use std::io::Write as _;
use std::process;

use clap::Parser;
use dis68k::{escape_controls, Disassembly, HunkAddress, HunkFile, HunkRange, RowKind, Symbol};

mod json;

/// How many unnamed calls `--verbose` lists.
const UNNAMED_CALLS_SHOWN: usize = 20;

/// Amiga 68k hunk executable disassembler
#[derive(Parser)]
#[command(name = "dis68k", version, about)]
struct Cli {
    /// Input Amiga hunk executable file
    input: String,

    /// Write output to file instead of stdout
    #[arg(short, long)]
    output: Option<String>,

    /// CPU variant for instruction decoding
    #[arg(short, long, default_value = "68000")]
    cpu: String,

    /// Show hunk structure info only (no disassembly)
    #[arg(long)]
    hunk_info: bool,

    /// Also look for code at this address. Can be repeated
    ///
    /// An address is an offset in hexadecimal, such as BE44. For a hunk other
    /// than 0, put its number and a colon first: 1:BE44
    #[arg(
        short,
        long,
        value_name = "[HUNK:]OFFSET",
        conflicts_with = "hunk_info"
    )]
    entry: Vec<HunkAddress>,

    /// Print only this part of the program. Can be repeated
    ///
    /// Offsets are in hexadecimal, and END is not included. Without START or
    /// END, the range reaches that end of the hunk. The whole program is
    /// still analysed.
    #[arg(
        short,
        long,
        value_name = "[HUNK:]START-END",
        allow_hyphen_values = true,
        conflicts_with = "hunk_info"
    )]
    range: Vec<HunkRange>,

    /// Read names for addresses from a file
    ///
    /// Each line has an address, written as for --entry, and a name. ';' and
    /// '#' start a comment. These names come before those in the program.
    #[arg(
        short,
        long,
        value_name = "FILE",
        conflicts_with_all = ["hunk_info", "no_symbols"]
    )]
    symbols: Option<String>,

    /// Write JSON instead of a listing
    #[arg(long, conflicts_with_all = ["no_hex", "no_line_numbers"])]
    json: bool,

    /// Disable labels and OS call names
    #[arg(long)]
    no_symbols: bool,

    /// Hide hex byte dump column
    #[arg(long)]
    no_hex: bool,

    /// Hide line numbers
    #[arg(long)]
    no_line_numbers: bool,

    /// Use uppercase mnemonics (MOVE instead of move)
    #[arg(long)]
    uppercase: bool,

    /// Describe the result on stderr, or list symbols with --hunk-info
    #[arg(short, long)]
    verbose: bool,
}

fn main() {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(output) => write_output(&cli, &output),
        Err(message) => fail(&message),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("Error: {message}");
    process::exit(1);
}

/// Produce everything that goes to stdout or the output file.
fn run(cli: &Cli) -> Result<String, String> {
    let data = std::fs::read(&cli.input).map_err(|e| format!("reading '{}': {e}", cli.input))?;
    let mut file =
        dis68k::parse_hunk_file(&data).map_err(|e| format!("parsing '{}': {e}", cli.input))?;
    for warning in &file.warnings {
        eprintln!("Warning: {warning}");
    }

    if cli.hunk_info {
        return Ok(match cli.json {
            true => json::structure(&file),
            false => hunk_info(&file, cli),
        });
    }

    let cpu = dis68k::CpuVariant::from_name(&cli.cpu).ok_or_else(|| {
        format!(
            "unknown CPU variant '{}'. Use: 68000, 68010, 68020, 68030, 68040, 68060",
            cli.cpu
        )
    })?;
    for &entry in &cli.entry {
        check_location(&file, entry)?;
    }
    for range in &cli.range {
        check_location(
            &file,
            HunkAddress {
                hunk: range.hunk,
                offset: range.start,
            },
        )?;
    }
    if let Some(path) = &cli.symbols {
        add_symbols(&mut file, path)?;
    }

    let options = dis68k::ListingOptions {
        show_hex: !cli.no_hex,
        show_addresses: true,
        show_line_numbers: !cli.no_line_numbers,
        uppercase: cli.uppercase,
        cpu,
        symbols: !cli.no_symbols,
        entries: cli.entry.clone(),
        ranges: cli.range.clone(),
    };
    let disassembly = dis68k::disassemble(&file, &options, Some(&dis68k::LvoResolver));
    for entry in &disassembly.failed_entries {
        eprintln!("Warning: no instruction starts at {}", show(*entry));
    }
    if cli.verbose {
        eprint!("{}", summary(&disassembly, &options));
    }

    if cli.json {
        return Ok(json::disassembly(&file, &disassembly));
    }
    let lines = disassembly.lines(&file, &options);
    Ok(lines.iter().map(|l| format!("{}\n", l.text)).collect())
}

/// An address as the options accept it.
fn show(address: HunkAddress) -> String {
    format!("{}:{:04X}", address.hunk, address.offset)
}

fn check_location(file: &HunkFile, address: HunkAddress) -> Result<(), String> {
    let hunk = file.hunks.iter().find(|hunk| hunk.index == address.hunk);
    let hunk = hunk.ok_or_else(|| format!("there is no hunk {}", address.hunk))?;
    let size = hunk.alloc_size.max(hunk.data.len() as u32);
    if address.offset > size {
        return Err(format!(
            "{} is outside hunk {}, which has {size:X} bytes (hexadecimal)",
            show(address),
            address.hunk,
        ));
    }
    Ok(())
}

/// Add the names in a symbol file to the hunks, before those already there.
fn add_symbols(file: &mut HunkFile, path: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("reading '{path}': {e}"))?;
    // A comment in an old encoding does no harm
    let text = String::from_utf8_lossy(&data);
    let symbols = dis68k::parse_symbols(&text).map_err(|e| format!("in '{path}': {e}"))?;

    let mut added = vec![Vec::new(); file.hunks.len()];
    for symbol in symbols {
        if let Err(message) = check_location(file, symbol.address) {
            eprintln!("Warning: '{path}' line {}: {message}", symbol.line);
            continue;
        }
        let hunks = &mut file.hunks.iter();
        if let Some(position) = hunks.position(|hunk| hunk.index == symbol.address.hunk) {
            added[position].push(Symbol {
                name: symbol.name,
                value: symbol.address.offset,
            });
        }
    }
    for (hunk, added) in file.hunks.iter_mut().zip(added) {
        hunk.symbols.splice(0..0, added);
    }
    Ok(())
}

/// Describe what was found, for `--verbose`.
fn summary(disassembly: &Disassembly<'_>, options: &dis68k::ListingOptions) -> String {
    let mut out = String::new();
    let mut named = 0;
    let mut unnamed = Vec::new();
    for part in &disassembly.hunks {
        let hunk = part.hunk;
        let size = |kinds: &[RowKind]| -> u32 {
            let rows = part.rows.iter().filter(|row| kinds.contains(&row.kind));
            rows.map(|row| row.size).sum()
        };
        let _ = write!(
            out,
            "Hunk {}: {} bytes of code, {} of text, {} of other data, {} not stored",
            hunk.index,
            size(&[RowKind::Instruction]),
            size(&[RowKind::Text]),
            size(&[RowKind::Data, RowKind::Fill]),
            size(&[RowKind::Reserved]),
        );
        // Functions are not marked without symbols
        if options.symbols {
            let functions = part.rows.iter().filter(|row| row.function.is_some());
            let _ = write!(out, "; {} functions", functions.count());
        }
        out.push('\n');
        for row in &part.rows {
            let call = row.comments.iter().any(|c| c.starts_with("_LVO"));
            named += usize::from(call);
            if row.unnamed_call {
                unnamed.push(show(HunkAddress {
                    hunk: hunk.index,
                    offset: row.offset,
                }));
            }
        }
    }
    if options.symbols {
        let _ = write!(
            out,
            "Library calls: {named} named, {} not named",
            unnamed.len()
        );
        if !unnamed.is_empty() {
            let shown = &unnamed[..unnamed.len().min(UNNAMED_CALLS_SHOWN)];
            let _ = write!(out, ": {}", shown.join(", "));
            if shown.len() < unnamed.len() {
                out.push_str(", ...");
            }
        }
        out.push('\n');
    }
    out
}

fn write_output(cli: &Cli, text: &str) {
    match &cli.output {
        Some(path) => {
            if let Err(e) = std::fs::write(path, text) {
                fail(&format!("writing '{path}': {e}"));
            }
        }
        None => print_to_stdout(text),
    }
}

/// Write to stdout, stopping quietly if the reader has gone away.
///
/// `print!` panics in that case, for example with `dis68k file | head`.
fn print_to_stdout(text: &str) {
    let mut stdout = std::io::stdout().lock();
    let result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush());
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            fail(&format!("writing output: {e}"));
        }
        _ => {}
    }
}

/// Describe the hunk structure of a file.
fn hunk_info(hunk_file: &HunkFile, cli: &Cli) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Amiga Hunk Executable: {}", cli.input);
    let _ = writeln!(
        out,
        "Hunks: {} (first: {}, last: {})",
        hunk_file.hunks.len(),
        hunk_file.first_hunk,
        hunk_file.last_hunk
    );
    out.push('\n');

    for hunk in &hunk_file.hunks {
        let _ = writeln!(
            out,
            "  Hunk {:2}: {:<16} mem={:<6} alloc={:>6} bytes  data={:>6} bytes",
            hunk.index,
            hunk.hunk_type,
            hunk.memory_type.to_string(),
            hunk.alloc_size,
            hunk.data.len(),
        );

        if let Some(name) = &hunk.name {
            let _ = writeln!(out, "           name: \"{}\"", escape_controls(name));
        }

        if !hunk.relocations.is_empty() {
            let total_relocs: usize = hunk.relocations.iter().map(|r| r.offsets.len()).sum();
            let targets: Vec<String> = hunk
                .relocations
                .iter()
                .map(|r| format!("hunk_{}", r.target_hunk))
                .collect();
            let _ = writeln!(
                out,
                "           relocations: {} entries -> [{}]",
                total_relocs,
                targets.join(", ")
            );
        }

        if !hunk.symbols.is_empty() {
            let _ = writeln!(out, "           symbols: {}", hunk.symbols.len());
            if cli.verbose {
                for sym in &hunk.symbols {
                    let name = escape_controls(&sym.name);
                    let _ = writeln!(out, "             0x{:08X}  {name}", sym.value);
                }
            }
        }

        if hunk.debug_data.is_some() {
            let _ = writeln!(out, "           debug data: present");
        }
    }

    out
}
