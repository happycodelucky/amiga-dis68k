# Amiga tools project instructions

Tools for Amiga software, written in Rust. Each is a library crate and a command-line program:

- `dis68k` and `dis68k-cli`: a disassembler for executables, object files and link libraries. It reads hunk-format files and prints Motorola 680x0 assembly
- `amiga-extract` and `amiga-extract-cli`: copies files out of ADF and IPF disk images, and converts them to PNG and WAV

## Rules

- The libraries do no I/O and have no dependencies. They take `&[u8]` only: no `std::fs`, `std::io::Read` or `std::net`. This keeps them usable from WebAssembly.
- Amiga files are big-endian. Read them with `from_be_bytes()`.
- Before committing, `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` must all pass. CI runs the same checks plus a WASM build.

## Project structure

```
crates/dis68k/src/
  lib.rs            — public API re-exports
  error.rs          — unified Error enum wrapping module errors
  hunk/             — Amiga hunk file format parser
    types.rs        — HunkFile, Hunk, Relocation, Symbol, MemoryType, HunkType
    parser.rs       — Cursor<'a> + parse_hunk_file(), for executables
    object.rs       — parse_object_file(), for object files and link libraries
    error.rs        — HunkError (no std::io dependency)
  m68k/             — 68k instruction decoder
    instruction.rs  — Instruction, Operand, Mnemonic, Size, Condition
    addressing.rs   — EffectiveAddress enum
    decode.rs       — decode_instruction() with two-level dispatch
    fpu.rs          — FPU instructions
    mmu.rs          — MMU and cache instructions, and MOVE16
    registers.rs    — which registers an instruction changes
    variants.rs     — CpuVariant enum, and CpuSet for the CPUs that have an instruction
  analysis/         — what a program does
    flow.rs         — finds code by following control flow, and reads jump tables
    strings.rs      — finds and quotes text
    values.rs       — tracks what registers hold, to name calls and operands
  symbols/          — name resolution
    amiga.rs        — LVO tables for libraries, devices and resources
    hardware.rs     — hardware registers and fields of library bases
    labels.rs       — names for every location referred to
    references.rs   — what operands and relocated pointers refer to
    resolver.rs     — SymbolResolver trait and implementations
    user.rs         — addresses, ranges and symbol files as people write them
  output/           — text formatting
    disassembly.rs  — works out what to print for each instruction or data item
    formatter.rs    — Instruction → Motorola syntax
    layout.rs       — divides each hunk into lines
    listing.rs      — writes the disassembly as text

crates/dis68k-cli/src/
  json.rs           — JSON output
  main.rs           — clap args, file I/O, output routing

crates/amiga-extract/src/
  lib.rs            — public API re-exports
  convert.rs        — chooses how to convert each file, and finds the files that belong together
  guess.rs          — finds pictures without a header and their palettes, for any game
  disk/             — disk images to files
    bits.rs         — BitTrack, the MFM bits of a track
    ipf.rs          — IPF to BitTracks
    extended_adf.rs — UAE extended ADF to BitTracks
    sectors.rs      — standard AmigaDOS tracks and plain ADF
    amigados.rs     — OFS and FFS
    sensible.rs     — Sensible Software's tracks and directory
  media/            — file formats
    iff.rs          — chunks
    picture.rs      — ILBM and PBM
    amos.rs         — sprites, icons, pictures and samples of AMOS
    long_palette.rs — palettes of 32 bits for each level
    cycling.rs      — colour cycling of ILBM and PBM
    raw_screen.rs   — screens without a header
    headerless.rs   — works out the layout of a picture from its pixels
    sound.rs        — 8SVX
    rjp.rs          — Richard Joseph's songs and instruments
    rjp/player.rs   — plays the songs
    paula.rs        — the sound chip: four voices mixed to stereo
    tiles.rs        — map tiles of Cannon Fodder
    marvin.rs       — pictures of Marvin's Marvellous Adventure
    rnc.rs          — RNC ProPack decompression
    powerpacker.rs  — PowerPacker decompression
    png.rs, wav.rs  — writers
    deflate.rs      — compression for PNG

crates/amiga-extract-cli/src/
  main.rs           — clap args, file I/O, reports
  paths.rs          — safe paths from names on a disk
```

## Plan

`docs/TASKS.md` lists what is done, what is next and the known gaps. Tick tasks off there when they are finished.

## Easy to get wrong

`docs/IMPLEMENTATION_NOTES.md` has the details.

1. The destination of MOVE is reversed: bits 11-9 are the register and 8-6 the mode. See `decode_move()` in `decode.rs`.
2. Mask hunk types with `0x1FFFFFFF` (`hunk_ids::ID_MASK`) before comparing them. Bit 30 is chip, bit 31 is fast and bit 29 is advisory.
3. A branch goes to `instruction_address + 2 + displacement`.
4. In ADDQ, SUBQ and shift counts, a 3-bit value of 0 means 8.
5. The bits of a MOVEM register list are in reverse order for `-(An)`.
6. Relocation IDs `0x3F7` and `0x3FD` have a different layout in object files than in executables.
7. AmigaDOS tracks store odd bits before even bits. Sensible Software's store even before odd, and number the sides the other way round.
8. Names on a disk are untrusted, and can differ only in case. Write files only to paths from `PathAllocator`.

## Reference

In `docs/research/`:

- `amiga-hunk-format.md`: the hunk file format
- `m68k-instruction-set.md`: 68k, FPU and MMU encodings, addressing modes and differences between CPUs
- `amiga-system-symbols.md`: LVO tables for exec, dos, intuition and graphics
- `sensible-disk-format.md`: tracks, directory and map tiles of Cannon Fodder's disks
- `amos-banks.md`: AMOS sprites, pictures and samples, and 32-bit palettes
- `richard-joseph-music.md`: songs and instruments of Richard Joseph's player

## Commands

```sh
cargo build                    # build everything
cargo test                     # run all tests (must stay green)
cargo run -p dis68k-cli -- <file>              # disassemble
cargo run -p dis68k-cli -- --hunk-info <file>  # inspect hunk structure
cargo run -p amiga-extract-cli -- --convert <image>...  # extract and convert
```

## Test fixtures

- The tests of `amiga-extract` build their disk images in `crates/amiga-extract/tests/common/mod.rs`. Do not commit images of real disks
- `test_startup.exe` and `test_sample.exe` are assembled by hand in `crates/dis68k/tests/snapshots.rs`, which also checks their listings against `tests/snapshots/`. `crates/dis68k-cli/tests/cli.rs` does the same for JSON. After an intended output change run `UPDATE_SNAPSHOTS=1 cargo test` and review the diff
- `test_multi_hunk.exe` is DMS, a third-party program. No test uses it; its redistribution rights are unconfirmed
- `crates/dis68k/tests/opcode_sweep.rs` holds an independent table of legal opcodes. Update it from the Programmer's Reference Manual, not from the decoder
- `crates/dis68k/tests/objdump.rs` compares the decoder with GNU `objdump`. It is ignored by default. Run it with `-- --ignored` after changing the decoder or the formatter
- For real Amiga binaries, place them in `tests/fixtures/` and reference via `include_bytes!`
