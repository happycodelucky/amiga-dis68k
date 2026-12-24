# dis68k: audit and task list

Audited 2026-12-23 at commit `dd4cfec`. M1 and most of M0 were finished the same day, and M2 on 2026-12-24; the task descriptions below keep the original findings.

**Finish line (proposed v1.0):** the listing is correct for real 68000-68020 programs, code and data are separated, OS calls carry the right names, and the output reassembles to the same bytes. Object files, overlays and everything above the 68020 come after 1.0: few Amiga games or applications need a later CPU.

## Where things stand

| Area | State | Evidence |
|---|---|---|
| 68000 decoding | Good | All 65,536 opcodes agree with a separate legality table, and decoded text agrees with GNU `objdump` |
| 68010/68020 | Integer set complete | Legality, mnemonic and length match the table for all 65,536 first words; compared with GNU `objdump` |
| 68030 and later, FPU | After 1.0 | Accepted by `--cpu`, but decoded as a 68020 |
| Hunk parsing | Good for executables | Object files and overlays are after 1.0 |
| OS call names | Correct but limited | Exec only, and only where A6 was visibly loaded: 101 of 157 calls in the 83 KB fixture |
| Labels and relocations | Good | In that fixture every label used is defined, and all targets agree with GNU `objdump` and the relocation tables |
| Code/data separation | None | Strings and zero padding are printed as instructions |

How the audit was done: a separately written table of legal 68000 opcodes, compared with the decoder over all 65,536 first words; hand-built hunk files; the AmigaOS `.fd` function lists from amitools; and a read-through of the listing for `test_multi_hunk.exe`. No third-party 68k disassembler was available, so the 68020+ findings rest on the published encodings and still need an external cross-check (T0.3).

Sizes: S is under about 50 lines, M is one module, L spans several modules.

---

## M0: Make the tests trustworthy

Do this first. The LVO errors survived because the table and its tests came from the same wrong document.

- [x] **T0.1 Opcode legality sweep (M).** Add a test that checks all 65,536 first words against an independent legality table (mask, match, allowed EA classes). *Done when:* it runs in `cargo test`, with today's failures listed as known and the list shrinking to zero in M1.
- [x] **T0.2 Snapshot tests (S).** Nothing in the test suite reads `tests/fixtures/`. Add full-listing snapshots for the fixtures and for small hand-built hunk files.
- [ ] **T0.3 External cross-check (M).** Compare decoded text and length with an independent tool (vasm, Musashi or Capstone) for each CPU. Needs a tool installed; keep it optional locally and run it in CI. *Status:* compared once by hand with GNU `objdump` 2.47 (Homebrew `m68k-elf-binutils`) on 2026-12-23: every opcode on all six CPUs with varied extension words, plus every position in the code of `test_multi_hunk.exe`. Wherever both decode an instruction they agree on mnemonic, operands and length. It found one bug, an empty `movem` register list printing nothing (fixed), and confirmed the gaps in M3. Still to do: put the comparison in the repo and run it in CI (Ubuntu package `binutils-m68k-linux-gnu`).
- [ ] **T0.4 Replace the fixtures (S).** `test_startup.exe` is malformed: its code size includes the `HUNK_END` word, so the listing ends with a bogus `ori.b #$F2,d0`. `test_multi_hunk.exe` is DMS, a third-party 1989-93 program; confirm it may be redistributed or replace it with a program built from our own source. *Status:* `test_startup.exe` is fixed and `test_sample.exe` added, both built in `tests/snapshots.rs`. No test uses `test_multi_hunk.exe`; keeping or removing it is still to be decided.
- [x] **T0.5 CI (S).** Add clippy with warnings denied (11 library warnings today), `cargo fmt --check`, and a `wasm32-unknown-unknown` build of the library.
- [x] **T0.6 Correct the docs (S).** `CLAUDE.md` says 39 tests and "Phase 3 not started"; `README.md` says 102 tests and its library example no longer compiles (`generate_listing` takes three arguments); `IMPLEMENTATION_NOTES.md` lists finished work as missing. Point `CLAUDE.md` here.

## M1: Fix wrong output

These produce incorrect results today. All were reproduced except where marked *(by reading)*.

### Symbols
- [x] **T1.1 Rebuild the LVO tables (M).** Wrong entries: exec 36 of 115 (-318 to -546), dos 26 of 62 (from -168), graphics 36 of 47 (from -198), intuition 25 of 58 (from -252). Example: exec -414 is `CloseLibrary`, but we print `WaitIO`. Generate the tables from `.fd` files, and correct `docs/research/amiga-system-symbols.md`. *Files:* `symbols/amiga.rs`. *Done when:* every entry matches the `.fd` order, and the test asserting `CloseLibrary` = -504 is gone.
- [x] **T1.2 Stop guessing exec (S).** Until T4.3 exists, name an A6 call only when A6 was visibly loaded from address 4; otherwise leave it unnamed. In the fixture, `jsr (-30,a6)` at `$138` is dos `Open` but is labelled `Supervisor`.

### Hunk parser (`hunk/parser.rs`, `hunk/types.rs`)
- [x] **T1.3 Chip and fast are swapped (S).** Bit 30 is chip and bit 31 is fast. The fixture's chip hunk is reported as `FAST`.
- [x] **T1.4 `0x3F7` in executables (S).** In a load file this ID means RELOC32SHORT (a V37 quirk). We read it as 32-bit data and reject the file.
- [x] **T1.5 `0x3FD` in executables (S)** *(by reading)*. `HUNK_RELRELOC32` uses 16-bit fields in load files; we skip it as 32-bit. Sources disagree on whether `0x3FD` or `0x3FE` carries this name, so check `doshunks.h` first. *Done following amitools; `doshunks.h` was not available to settle it.*
- [x] **T1.6 Missing `HUNK_END` (S).** The next CODE/DATA/BSS block must start a new hunk. Today both hunks get index 0.
- [x] **T1.7 Hunk names are lost (S).** `HUNK_NAME` before its hunk is dropped.
- [x] **T1.8 Hunk type flags and unknown IDs (S).** A debug hunk with bit 29 set aborts the parse. Treat unknown high IDs as skippable debug data, and decide on a policy for bit 29.
- [x] **T1.9 Size table length (S)** *(by reading)*. Read `last - first + 1` entries, not the table-size field; they differ in overlay files.
- [x] **T1.10 Validate relocations (S).** Offsets past the end of the hunk and nonexistent target hunks are accepted silently. Report them as warnings.

### Decoder (`m68k/decode.rs`)
- [x] **T1.11 `CHK Dx,D4` decodes as `EXT.W` (S).** The EXT mask `0xFEB8` ignores bit 8. Affects `$4980`-`$4987`.
- [x] **T1.12 Check addressing modes (M).** Give each instruction its allowed EA classes and reject the rest. Removes the 4,249 false instructions, such as `lea d0,a0` and `clr.l a0`. Some modes (`tst` on An, PC-relative or immediate; `cmpi` on PC-relative) become legal on the 68020.
- [x] **T1.13 `dc.w` swallows bytes (S).** For 168 opcodes (illegal `move.b <ea>,An`) the extension words are consumed but only the first word is printed, so bytes vanish. Rewind before emitting `dc.w`.
- [x] **T1.14 `CAS` registers and sizes (S).** The compare register is read from the wrong bits: `cas.l d1,d2,(a0)` prints `d0,d2`. `CAS.B` and `CAS.W` are not recognised, and `MOVES.L` is decoded as `CAS.W`.
- [x] **T1.15 Suppressed base registers (S).** Full-format addressing prints `a0` or `pc` when the base is suppressed. Print `za0`/`zpc` or omit the base.
- [x] **T1.16 68000 scale bits (S)** *(by reading)*. In 68000/68010 mode the scale field is still printed as `*2`, `*4` or `*8`.

### Output (`output/`)
- [x] **T1.17 Data bytes dropped after strings (S).** The byte after an odd-length string is skipped even when it is not zero.
- [x] **T1.18 Invalid `dc.w #$F200` (S).** Data directives must not carry `#`.
- [x] **T1.19 Bit field width 32 prints as 0 (S).** `bftst d0{0:0}` should be `{0:32}`.
- [x] **T1.20 `PACK`/`UNPK` adjustment (S).** `$FFF0` prints as `$FFFFFFF0`.
- [x] **T1.21 Broken pipe panic (S).** `dis68k file | head` panics. Write through a locked handle and exit quietly on `BrokenPipe`.

## M2: Labels, relocations and cross-references

- [x] **T2.1 Address by hunk and offset (M).** Resolvers take a bare `u32`, so offset `$10` in hunk 0 and hunk 2 are indistinguishable. Introduce `(hunk, offset)` addresses through `SymbolResolver`. *Blocks the rest of M2 and M4.*
- [x] **T2.2 Use relocations in code (M).** 42 absolute `jsr`/`jmp` operands in the fixture print as raw numbers, and code relocations are ignored. Resolve each to a label in its target hunk. Only relocated absolute operands should create labels.
- [x] **T2.3 Labels for every reference (M).** Cover `lea`, `pea`, `move` and other operands, PC-relative operands (about 930 unresolved in the fixture) and long branches, which are currently skipped.
- [x] **T2.4 No undefined labels (S).** Targets inside another instruction must print as `label+n` or an `equ`.
- [x] **T2.5 Labels in data and BSS (M).** Print symbols and labels at their offsets, splitting strings, longwords and `ds.b` around them. Show reserved space beyond stored data.
- [x] **T2.6 Merge the duplicate formatters (S).** `format_instruction` and `format_instruction_with_resolver` are near copies.

## M3: Complete 68010-68020 integer support

An undecoded instruction also makes its extension words print as code, so these gaps caused damage beyond the instruction itself. Every form was compared with GNU `objdump`. Encodings with reserved bits set, and `MOVEC` with a control register that the 68020 does not have, print as data.

- [x] **T3.1 `MULU.L`, `MULS.L`, `DIVU.L`, `DIVS.L`, `DIVUL`, `DIVSL` (M).** Highest value: compilers targeting the 68020 emit these often.
- [x] **T3.2 68010 set (M).** `MOVEC` (with control register names), `MOVES`, `RTD`, `MOVE` from CCR, `BKPT` (currently printed as `pea a1`).
- [x] **T3.3 `CHK.L`, `CHK2`, `CMP2`, `CAS2` (M).** `CHK.L` currently prints as `clr.b`.
- [x] **T3.4 `CALLM`, `RTM` (S).** 68020 only.
- [x] **T3.5 `TRAPcc` size suffix (S).** The word and long forms print identically.
- [x] **T3.6 Fill in `cpu_required` (S).** It is often wrong for 68020 addressing modes.

## M4: Analysis

- [x] **T4.1 Follow control flow (L).** Trace from the entry point, relocated code pointers and symbols; treat unreached bytes as data. *Done when:* text and zero padding in the fixture no longer appear as instructions.
- [x] **T4.2 Data inside code hunks (M).** Share string, longword and fill detection with data hunks. Collapse long zero runs, escape quotes, and accept ESC, tab and newline in strings.
- [x] **T4.3 Track library bases (L).** Follow A6 from address 4, through `OpenLibrary` with a known name, to the slot where the base is saved and back. The fixture shows the pattern: `move.l d0,(27800,a4)` at `$40`, then `movea.l (27800,a4),a6` at `$116`. *Done when:* each of its 157 A6 calls is correctly named or left unnamed. Result: 152 are named and 2 are not, because either exec or dos can be in A6 there. The other 3 are in a boot block at `$BE38` that the program writes to disks but never runs, so it is listed as data. Naming it as an entry point (T5.3) decodes it.
- [x] **T4.4 Jump tables (M).** Recognise `jmp (d8,pc,Xn)` and offset tables so their targets are traced.
- [x] **T4.5 More libraries (S each).** gadtools, utility, layers, icon, workbench, asl, diskfont, expansion, iffparse, and device vectors.
- [x] **T4.6 Hardware and structure names (M).** Custom chip registers (`$DFF000`), CIA registers and common exec offsets.
- [x] **T4.7 Functions and cross-references (M).** Mark function starts and list callers.

## M5: Command line for analysis

The aim is to read and analyse programs, not to rebuild them, so reassembly and release work moved to after 1.0.

- [ ] **T5.3 CLI polish (S).** Entry points and address ranges, a user symbol file, JSON output, and `--verbose` that does something outside `--hunk-info`.

## After 1.0

- [ ] **T5.1 Reassembly mode (L).** Emit real `section` directives, `.s`/`.w`/`.l` on branches (dropped today, so sizes are lost), signed `link` displacements and forced displacement sizes, with no address or hex columns. Symbols that repeat a name, or that match a generated one such as `loc_001A`, must be made unique.
- [ ] **T5.2 Round-trip test (M).** Disassemble, assemble with vasm, and compare bytes for every fixture. Needs T5.1. This is the strongest correctness check available.
- [ ] **T5.4 Release (S).** Licence file, crate metadata, API docs, changelog and prebuilt binaries.
- [ ] FPU (68881/68882, 68040, 68060).
- [ ] Per-CPU availability. `CpuVariant` assumes each CPU is a superset of the last. That is untrue for `CALLM` and `RTM` (68020 only, checked as a special case), `MOVEP` on the 68060 and others. Use a set of supported CPUs.
- [ ] 68030/68040/68060 MMU and cache instructions, `MOVE16`, `LPSTOP`, and the 68060's `HALT` and `PULSE`.
- [ ] Object files and libraries (`HUNK_UNIT`, `HUNK_LIB`, `HUNK_INDEX`) with `HUNK_EXT` parsed.
- [ ] Overlay executables, which currently stop at the overlay hunk.
- [ ] `HUNK_DEBUG` line information. Only the last debug block per hunk is kept today.
- [ ] WASM front end.
- [ ] Raw binary input with a load address, for code that is not in a hunk file (boot blocks, trackloaded games).

## Order

M0 and M1 first; T1.1 is worth doing on day one. T2.1 must land before the rest of M2 and before T4.1 and T4.3. M3 is independent and can run alongside M2.

## Sources

- LVO order: amitools [`exec`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/exec_lib.fd), [`dos`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/dos_lib.fd), [`graphics`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/graphics_lib.fd), [`intuition`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/intuition_lib.fd)
- Hunk rules: [amitools `HunkReader.py`](https://github.com/cnvogelg/amitools/blob/main/amitools/binfmt/hunk/HunkReader.py), [hunk format wiki](http://amiga-dev.wikidot.com/file-format:hunk)
- Encodings: [M68000 Family Programmer's Reference Manual](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf) (cited for the implementer; not re-read during this audit)
