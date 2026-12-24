# CLAUDE.md — Project Instructions for dis68k

## What This Project Is

An Amiga 68k binary executable disassembler written in Rust. It reads Amiga hunk-format executables and produces human-readable Motorola 68000 assembly output. Structured as a workspace with a library crate (`dis68k`) and a CLI binary (`dis68k-cli`).

## Key Constraints

- **Library must have no I/O** — `dis68k` takes `&[u8]` input only. No `std::fs`, no `std::io::Read`, no `std::net`. This is intentional for future WASM targeting.
- **Big-endian everywhere** — Amiga/68k is big-endian. All binary parsing uses explicit `from_be_bytes()` / `to_be_bytes()`.
- **Before committing** — `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` must all pass. CI runs the same checks plus a WASM build.

## Project Structure

```
crates/dis68k/src/
  lib.rs            — public API re-exports
  error.rs          — unified Error enum wrapping module errors
  hunk/             — Amiga hunk file format parser
    types.rs        — HunkFile, Hunk, Relocation, Symbol, MemoryType, HunkType
    parser.rs       — Cursor<'a> + parse_hunk_file()
    error.rs        — HunkError (no std::io dependency)
  m68k/             — 68k instruction decoder
    instruction.rs  — Instruction, Operand, Mnemonic, Size, Condition
    addressing.rs   — EffectiveAddress enum (14 addressing modes)
    decode.rs       — decode_instruction() with two-level dispatch
    registers.rs    — which registers an instruction changes
    variants.rs     — CpuVariant enum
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
```

## Implementation Plan

`docs/TASKS.md` is the working plan: what is done, what is next, and the known gaps. Tick off tasks there as they are finished.

## Critical Technical Details

Read `docs/IMPLEMENTATION_NOTES.md` for detailed technical gotchas. The most important ones:

1. **MOVE destination EA is reversed** — bits 11-9=register, 8-6=mode (opposite of source EA). See `decode_move()` in `decode.rs`.
2. **Hunk type masking** — always `& 0x1FFFFFFF` (`hunk_ids::ID_MASK`) before comparing to hunk type constants (bit 30 = chip, bit 31 = fast, bit 29 = advisory).
3. **Branch displacement** — target = `instruction_address + 2 + displacement` (PC already advanced past opcode word).
4. **ADDQ/SUBQ and shift counts** — a 3-bit data value of 0 means 8, not 0.
5. **MOVEM register list** — bit order reverses for predecrement mode `-(An)`.

## Research Documents

Detailed reference material in `docs/research/`:
- `amiga-hunk-format.md` — complete hunk file format spec
- `m68k-instruction-set.md` — 68k instruction encoding, all EA modes, CPU variants
- `amiga-system-symbols.md` — Amiga OS LVO tables (exec, dos, intuition, graphics)

## Commands

```sh
cargo build                    # build everything
cargo test                     # run all tests (must stay green)
cargo run -p dis68k-cli -- <file>              # disassemble
cargo run -p dis68k-cli -- --hunk-info <file>  # inspect hunk structure
```

## Test Fixtures

- `test_startup.exe` and `test_sample.exe` are assembled by hand in `crates/dis68k/tests/snapshots.rs`, which also checks their listings against `tests/snapshots/`. `crates/dis68k-cli/tests/cli.rs` does the same for JSON. After an intended output change run `UPDATE_SNAPSHOTS=1 cargo test` and review the diff
- `test_multi_hunk.exe` is DMS, a third-party program. No test uses it; its redistribution rights are unconfirmed
- `crates/dis68k/tests/opcode_sweep.rs` holds an independent table of legal opcodes. Update it from the Programmer's Reference Manual, not from the decoder
- For real Amiga binaries, place them in `tests/fixtures/` and reference via `include_bytes!`
