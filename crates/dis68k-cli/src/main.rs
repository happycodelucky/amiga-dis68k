use clap::Parser;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process;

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

    /// Disable Amiga OS symbol resolution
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

    /// Show additional debug information
    #[arg(short, long)]
    verbose: bool,
}

fn main() {
    let cli = Cli::parse();

    let data = match std::fs::read(&cli.input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Error reading '{}': {}", cli.input, e);
            process::exit(1);
        }
    };

    let hunk_file = match dis68k::parse_hunk_file(&data) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("Error parsing '{}': {}", cli.input, e);
            process::exit(1);
        }
    };

    for warning in &hunk_file.warnings {
        eprintln!("Warning: {warning}");
    }

    if cli.hunk_info {
        print_to_stdout(&hunk_info(&hunk_file, &cli));
        return;
    }

    let cpu = dis68k::CpuVariant::from_name(&cli.cpu).unwrap_or_else(|| {
        eprintln!(
            "Unknown CPU variant '{}'. Use: 68000, 68010, 68020, 68030, 68040, 68060",
            cli.cpu
        );
        process::exit(1);
    });

    let options = dis68k::ListingOptions {
        show_hex: !cli.no_hex,
        show_addresses: true,
        show_line_numbers: !cli.no_line_numbers,
        uppercase: cli.uppercase,
        cpu,
        symbols: !cli.no_symbols,
    };

    // Only exec.library calls are named, and only where A6 is known to hold
    // ExecBase. Other libraries need base tracking (T4.3 in docs/TASKS.md).
    let resolver: Option<Box<dyn dis68k::SymbolResolver>> = if !cli.no_symbols {
        let mut composite = dis68k::CompositeResolver::new();
        composite.add(Box::new(dis68k::LvoResolver::new("exec")));
        Some(Box::new(composite))
    } else {
        None
    };

    let listing = dis68k::generate_listing(&hunk_file, &options, resolver.as_deref());

    // Write output
    let output_text: String = listing.iter().map(|l| format!("{}\n", l.text)).collect();

    if let Some(path) = &cli.output {
        if let Err(e) = std::fs::write(path, &output_text) {
            eprintln!("Error writing '{}': {}", path, e);
            process::exit(1);
        }
    } else {
        print_to_stdout(&output_text);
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
            eprintln!("Error writing output: {e}");
            process::exit(1);
        }
        _ => {}
    }
}

/// Describe the hunk structure of a file.
fn hunk_info(hunk_file: &dis68k::HunkFile, cli: &Cli) -> String {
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
            let _ = writeln!(out, "           name: \"{}\"", name);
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
                    let _ = writeln!(out, "             0x{:08X}  {}", sym.value, sym.name);
                }
            }
        }

        if hunk.debug_data.is_some() {
            let _ = writeln!(out, "           debug data: present");
        }
    }

    out
}
