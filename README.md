# dis68k — Amiga 68k Hunk Executable Disassembler

 > **AI Experiment** — This project was researched, designed, and implemented entirely by
 > [Claude Opus 4.6](https://www.anthropic.com/claude) (Anthropic's AI assistant) as an
 > exercise in AI-driven systems programming. The Amiga hunk format specification,
 > Motorola 68000 instruction encoding, and Amiga OS system symbol tables were all
 > researched and synthesised by the model, with the resulting Rust code generated
 > across multiple conversational sessions. No guarantees are made regarding
 > completeness, correctness, or fitness for any particular purpose. Use at your own
 > discretion — and file issues if you spot bugs.

A Rust-based disassembler for Commodore Amiga 68k executable files (hunk format). Reads compiled Amiga binaries and produces human-readable Motorola 68000 assembly output with line numbers, hex dumps, section headers, and symbol annotations.

## Features

- Parses the Amiga Hunk executable format (HUNK_CODE, HUNK_DATA, HUNK_BSS, HUNK_RELOC32, HUNK_SYMBOL, HUNK_DEBUG, and more)
- Decodes all core MC68000 instructions across all 14 addressing modes
- 68010 and 68020 support: the full integer instruction set, including extended addressing modes, bit fields, long multiply and divide, and `MOVEC`
- Motorola assembly syntax output with configurable formatting
- Line numbers, address column, hex byte dumps
- Labels for branches, PC-relative operands and relocated addresses, across hunks
- ASCII string detection in data sections
- Hunk structure inspection mode (`--hunk-info`)
- Library crate with no filesystem or network dependencies (WASM-ready design)

## Project Structure

```text
dis68k/
  Cargo.toml                    # Workspace root
  crates/
    dis68k/                     # Library crate (no I/O, takes &[u8])
      src/
        lib.rs                  # Public API re-exports
        error.rs                # Unified Error enum
        hunk/                   # Amiga hunk file parser
          types.rs              # HunkFile, Hunk, Relocation, Symbol, etc.
          parser.rs             # Cursor<'a> + parse_hunk_file(&[u8])
          error.rs              # HunkError
        m68k/                   # 68k instruction decoder
          instruction.rs        # Instruction, Operand, Mnemonic, Size, Condition
          addressing.rs         # EffectiveAddress (14 addressing modes)
          decode.rs             # decode_instruction() — two-level dispatch decoder
          registers.rs          # Which registers an instruction changes
          variants.rs           # CpuVariant enum (68000–68060)
        analysis/               # What a program does
          flow.rs               # Finds code by following control flow
          strings.rs            # Finds and quotes text
          values.rs             # Tracks registers, to name calls and operands
        output/                 # Disassembly output formatting
          formatter.rs          # Instruction → Motorola syntax text
          layout.rs             # Divides each hunk into lines
          listing.rs            # Full listing generator (walks hunks, formats output)
        symbols/                # Name resolution
          amiga.rs              # LVO tables
          hardware.rs           # Hardware registers and fields of library bases
          labels.rs             # Names for every location referred to
          references.rs         # Finds what operands and pointers refer to
          resolver.rs           # SymbolResolver trait and implementations
    dis68k-cli/                 # CLI binary
      src/
        main.rs                 # clap argument parsing, file I/O, output
  docs/
    research/                   # Technical reference documents
      amiga-hunk-format.md      # Hunk file format specification
      m68k-instruction-set.md   # 68k instruction encoding reference
      amiga-system-symbols.md   # Amiga OS LVO tables (exec, dos, etc.)
  tests/
    fixtures/                   # Executables, most built by crates/dis68k/tests/snapshots.rs
    snapshots/                  # Expected listings
```

## Building

```sh
cargo build --release
```

The binary is produced at `target/release/dis68k`.

## Usage

```text
dis68k [OPTIONS] <input-file>

Arguments:
  <input-file>              Amiga hunk executable to disassemble

Options:
  -o, --output <file>       Write output to file (default: stdout)
  -c, --cpu <variant>       CPU variant: 68000, 68010, 68020, 68030, 68040, 68060
                            (default: 68000)
      --hunk-info           Show hunk structure info only (no disassembly)
      --no-symbols          Disable labels and OS call names
      --no-hex              Hide hex byte dump column
      --no-line-numbers     Hide line numbers
      --uppercase           Use uppercase mnemonics (MOVE instead of move)
  -v, --verbose             Show additional debug information
  -h, --help                Print help
  -V, --version             Print version
```

### Examples

Disassemble a binary:

```sh
dis68k program.exe
```

Output (from `tests/fixtures/test_startup.exe`):

```text
    1  ; Amiga Hunk Executable Disassembly
    2  ; Hunks: 1
    3
    4
    5  ; ──── SECTION hunk_0, CODE (hunk 0, 40 bytes, mem=ANY) ────
    6
    7  ; Program entry
    8  00000000  2C780004              movea.l  ($0004).w,a6
    9  00000004  43FA0016              lea.l    (loc_001C,pc),a1
   10  00000008  7000                  moveq    #0,d0
   11  0000000A  4EAEFDD8              jsr      (-552,a6)  ; _LVOOpenLibrary
   12  0000000E  2640                  movea.l  d0,a3
   13  00000010  4A80                  tst.l    d0
   14  00000012  67000004              beq      loc_0018
   15  00000016  4E75                  rts
   16  loc_0018:
   17  00000018  70FF                  moveq    #-1,d0
   18  0000001A  4E75                  rts
   19  loc_001C:
   20  0000001C                        dc.b     "dos.library",0
```

Inspect hunk structure without disassembly:

```sh
dis68k --hunk-info program.exe
```

```text
Amiga Hunk Executable: program.exe
Hunks: 3 (first: 0, last: 2)

  Hunk  0: HUNK_CODE        mem=ANY    alloc=  2048 bytes  data=  2048 bytes
           relocations: 5 entries -> [hunk_1, hunk_2]
           symbols: 3
  Hunk  1: HUNK_DATA        mem=CHIP   alloc=   512 bytes  data=   512 bytes
  Hunk  2: HUNK_BSS         mem=ANY    alloc=  4096 bytes  data=     0 bytes
```

## Running Tests

```sh
cargo test
```

The suite checks every possible opcode word against a separate table of legal instructions, and compares full listings with the files in `tests/snapshots/`. After an intended output change, run `UPDATE_SNAPSHOTS=1 cargo test --test snapshots` and review the diff.

## Library Usage

The `dis68k` crate can be used independently of the CLI. All input is via `&[u8]` — no filesystem access in the library.

```rust,no_run
use dis68k::{parse_hunk_file, decode_instruction, CpuVariant};

// Parse a hunk file
let data = std::fs::read("program.exe").unwrap();
let hunk_file = parse_hunk_file(&data).unwrap();

// Decode a single instruction from raw bytes
let code = &[0x4E, 0x75]; // RTS
let inst = decode_instruction(code, 0, 0, CpuVariant::M68000).unwrap();
assert_eq!(inst.mnemonic, dis68k::Mnemonic::Rts);

// Generate a full listing
let options = dis68k::ListingOptions::default();
let listing = dis68k::generate_listing(&hunk_file, &options, None);
for line in &listing {
    println!("{}", line.text);
}
```

## Implementation Status

| Phase | Status | Description |
|-------|--------|-------------|
| 1. Hunk Parser | Done | Parse all common hunk types, relocations, symbols |
| 2. 68000 Decoder | Done | All core MC68000 instructions, 14 addressing modes |
| 2b. Formatter/Listing | Done | Motorola syntax, listing with addresses/hex/line numbers |
| 3. Symbol Resolution | Partial | Labels and relocations done. Only exec calls are named |
| 4. 68010 and 68020 | Done | Every integer instruction and addressing mode |
| 5. Advanced Analysis | Planned | Library base tracking, function detection, cross-refs |

`--cpu 68030`, `68040` and `68060` are accepted but decode the same instructions as `68020`, without `CALLM` and `RTM`. FPU, MMU and cache instructions are printed as `dc.w`. Support for anything above the 68020 is planned for after 1.0.

See [docs/TASKS.md](docs/TASKS.md) for the detailed plan and known gaps.

## Architecture

The library separates concerns into five modules:

- **hunk** — Binary format parsing. Knows nothing about 68k instructions.
- **m68k** — Instruction decoding. Knows nothing about Amiga file formats.
- **analysis** — Works out which bytes are code, where jump tables lead, and which library each call goes to.
- **output** — Text formatting. Converts structured data to display strings.
- **symbols** — Name resolution. Maps addresses/offsets to human-readable names.

The CLI is a thin wrapper that reads files and calls the library. This separation means the library can be reused in a WASM-based web disassembler, a GUI application, or as part of a larger analysis toolchain.

## Research Documents

Detailed technical references are in `docs/research/`:

- **amiga-hunk-format.md** — Complete hunk file format specification with all type IDs, relocation structures, symbol table encoding, overlay hunks, and memory flags
- **m68k-instruction-set.md** — 68k instruction encoding reference covering opcode grouping (bits 15-12), all 14 EA modes, extension word formats, condition codes, register set, and CPU variant differences (68000-68060)
- **amiga-system-symbols.md** — Amiga OS Library Vector Offset (LVO) tables for exec, dos, intuition and graphics.library. The built-in tables also cover gadtools, utility, layers, icon, workbench, asl, diskfont, expansion, iffparse and others

## References

- [Motorola M68000 Family Programmer's Reference Manual](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf)
- [MC68020 User's Manual](https://www.nxp.com/docs/en/data-sheet/MC68020UM.pdf) — 68020-specific instruction encodings
- [68k.hax.com](http://68k.hax.com/) — Per-instruction encoding reference (BFEXTU, BFINS, etc.)
- [Amiga Hunk File Format](http://amiga-dev.wikidot.com/file-format:hunk)
- [AmigaDOS Technical Reference Manual](https://archive.org/details/AmigaDOS_Technical_Reference_Manual_1985_Commodore)
- [MC680x0 Reference](https://amigasourcecodepreservation.gitlab.io/mc680x0-reference/) — Amiga-focused 68k reference
- [resrc4](https://github.com/rolsen74/resrc4) — Existing Rust Amiga disassembler
- [Musashi](https://github.com/kstenerud/Musashi) — Comprehensive C 68k emulator/disassembler (used as reference for bit field and extended addressing encodings)
