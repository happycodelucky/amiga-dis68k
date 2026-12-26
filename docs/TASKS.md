# dis68k tasks

Version 1.0 is finished when the listing is correct for real 68000, 68010 and 68020 programs, with code kept apart from data and the right names on OS calls. Reassembly and overlays come after that. Later CPUs, object files and link libraries were not needed for 1.0, but are done too.

## Where things stand

| Area | State |
|---|---|
| 68000, 68010 and 68020 decoding | Every integer instruction. All 65,536 first words match a separate table for legality, mnemonic and length, and the decoded text agrees with GNU `objdump` |
| 68030, 68040, 68060, FPU and MMU | Every instruction, including those of the 68851. Wherever GNU `objdump` decodes a valid encoding, the text agrees |
| Hunk files | Executables, object files and link libraries, but not overlays. Objects and libraries have only been tested with files built by hand |
| Labels and relocations | Every reference gets a label |
| Code and data | Told apart by following the program |
| Library calls | In `test_multi_hunk.exe`, 152 of 157 are named. For 2, either exec or dos can be in A6. The other 3 are in a boot block at `$BE38` that the program writes to disk but never runs. `--entry BE44` decodes it |

Sizes: S is under about 50 lines, M is one module and L spans several.

## Left to do for 1.0

- [ ] T0.3 Cross-check against another disassembler in CI (M). Compare text and length with GNU `objdump` for each CPU (Ubuntu package `binutils-m68k-linux-gnu`, Homebrew `m68k-elf-binutils`). Keep it optional locally. A one-off run with version 2.47 covered every opcode on all six CPUs and every position in the code of `test_multi_hunk.exe`. Wherever both decode an instruction they agree on mnemonic, operands and length.
- [ ] T0.4 Decide what to do with `test_multi_hunk.exe` (S). It is DMS, a third-party program from 1989-93. Confirm that it may be redistributed, or replace it with a program built from our own source. No test uses it.

## After 1.0

- [ ] T5.1 Reassembly mode (L). Emit real `section` directives, `.s`/`.w`/`.l` on branches (dropped today, so sizes are lost), signed `link` displacements and forced displacement sizes, with no address or hex columns. Symbols that repeat a name, or that match a generated one such as `loc_001A`, must be made unique.
- [ ] T5.2 Round-trip test (M). Disassemble, assemble with vasm, and compare bytes for every fixture. Needs T5.1. No other check covers as much.
- [ ] T5.4 Release (S). Licence file, crate metadata, API docs, changelog and prebuilt binaries.
- [ ] Check object files and libraries against real ones (S), such as `amiga.lib` or the output of an Amiga compiler.
- [ ] External symbols in a `movem` register list and in FPU immediates such as `fmove.s #_x,fp0` (S). An instruction with one prints as data.
- [ ] Overlay executables, which currently stop at the overlay hunk.
- [ ] `HUNK_DEBUG` line information. Only the last debug block per hunk is kept today.
- [ ] WASM front end.
- [ ] Raw binary input with a load address, for code that is not in a hunk file (boot blocks, trackloaded games).

## Done

### M0: Tests

- [x] T0.1 Check all 65,536 first words against an independent table of legal opcodes.
- [x] T0.2 Compare full listings of the fixtures with snapshots.
- [x] T0.5 Run clippy, `cargo fmt` and a WebAssembly build in CI.
- [x] T0.6 Correct the docs.

### M1: Wrong output

Symbols:

- [x] T1.1 Rebuild the LVO tables for exec, dos, graphics and intuition from `.fd` files.
- [x] T1.2 Name a call only when it is known which library is in A6.

Hunk parser:

- [x] T1.3 Chip and fast memory flags were swapped.
- [x] T1.4 Read `0x3F7` as RELOC32SHORT in executables.
- [x] T1.5 Read `0x3FD` as RELRELOC32 with 16-bit fields in executables. This follows amitools; sources disagree on whether `0x3FD` or `0x3FE` has this name.
- [x] T1.6 Accept a missing `HUNK_END`.
- [x] T1.7 Keep hunk names.
- [x] T1.8 Skip unknown debug and advisory hunks.
- [x] T1.9 Read `last - first + 1` hunk sizes, whatever the table size says.
- [x] T1.10 Warn about relocations outside their hunk or to a missing one.

Decoder:

- [x] T1.11 `CHK Dx,D4` decoded as `EXT.W`.
- [x] T1.12 Reject addressing modes that an instruction does not allow.
- [x] T1.13 `dc.w` for an illegal opcode dropped the words after it.
- [x] T1.14 `CAS` registers and sizes.
- [x] T1.15 Suppressed base registers.
- [x] T1.16 Ignore scale bits on the 68000 and 68010.

Output:

- [x] T1.17 A byte was lost after strings of odd length.
- [x] T1.18 `dc.w` printed a `#`.
- [x] T1.19 A bit field width of 32 printed as 0.
- [x] T1.20 `PACK` and `UNPK` adjustments printed as 32 bits.
- [x] T1.21 `dis68k file | head` panicked.

### M2: Labels and relocations

- [x] T2.1 Address everything by hunk and offset.
- [x] T2.2 Use relocations in code.
- [x] T2.3 Label every reference.
- [x] T2.4 Never use a label that is not defined.
- [x] T2.5 Labels in data and BSS.
- [x] T2.6 Merge the two formatters.

### M3: 68010 and 68020

Encodings with reserved bits set print as data, and so does `MOVEC` with a control register that the 68020 does not have.

- [x] T3.1 `MULU.L`, `MULS.L`, `DIVU.L`, `DIVS.L`, `DIVUL` and `DIVSL`.
- [x] T3.2 `MOVEC`, `MOVES`, `RTD`, `MOVE` from CCR and `BKPT`.
- [x] T3.3 `CHK.L`, `CHK2`, `CMP2` and `CAS2`.
- [x] T3.4 `CALLM` and `RTM`, on the 68020 only.
- [x] T3.5 Size suffix on `TRAPcc`.
- [x] T3.6 Fill in `cpu_required`.

### M4: Analysis

- [x] T4.1 Follow control flow to find code.
- [x] T4.2 Find strings, longwords and fills inside code hunks.
- [x] T4.3 Track library bases through registers and variables.
- [x] T4.4 Read jump tables.
- [x] T4.5 More libraries, devices and resources.
- [x] T4.6 Names for hardware registers and exec fields.
- [x] T4.7 Mark functions and list their callers.

### M5: Command line

- [x] T5.3 Entry points, ranges, symbol files, JSON and a useful `--verbose`.

### M6: Later CPUs, object files and libraries

- [x] T6.1 A set of CPUs for each instruction, instead of a first CPU.
- [x] T6.2 FPU: 68881, 68882, and what the 68040 and 68060 added.
- [x] T6.3 MMU: 68851, 68030, 68040 and 68060.
- [x] T6.4 `CINV`, `CPUSH`, `MOVE16`, `LPSTOP`, `HALT`, `PULSE` and the later `MOVEC` registers.
- [x] T6.5 Object files and link libraries, with `HUNK_EXT` and every relocation type.
- [x] T6.6 Names for external symbols in operands and data, and library calls through variables such as `_DOSBase`.
- [x] T6.7 `--unit`, and units in `--hunk-info` and JSON.
- [x] T6.8 Fixes from the review of M6:
  - [x] No crash on a load near the end of the 32-bit address range.
  - [x] A limit on names that a HUNK_INDEX repeats, so a small library cannot fill memory.
  - [x] The range check of relocations works where `usize` has 32 bits (WebAssembly).
  - [x] Symbols in bit numbers, `link`, `movep`, `stop`, `rtd`, `pack` and `unpk` no longer turn code into data.
  - [x] References of type 131 on operands such as `(d16,An)` keep their name.
  - [x] A relocated source no longer hides the register or variable that is the destination.
  - [x] `fmovem`, `fsave`, `psave` and `move16` overwrite every byte they write when values are tracked.
  - [x] Exported variables count as changed by other units.

## Sources

- LVO order: amitools [`exec`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/exec_lib.fd), [`dos`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/dos_lib.fd), [`graphics`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/graphics_lib.fd) and [`intuition`](https://github.com/cnvogelg/amitools/blob/main/amitools/data/fd/intuition_lib.fd)
- Hunk rules: amitools [`HunkReader.py`](https://github.com/cnvogelg/amitools/blob/main/amitools/binfmt/hunk/HunkReader.py) and the [hunk format wiki](http://amiga-dev.wikidot.com/file-format:hunk)
- Object files and libraries: the source of [vlink](http://sun.hasenbraten.de/vlink/) and vasm
- Encodings: [M68000 Family Programmer's Reference Manual](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf)

# amiga-extract tasks

Finished: ADF, extended ADF and IPF images, OFS and FFS, Sensible Software's disks, RNC method 1, PowerPacker, and conversion of ILBM, PBM, colour cycling, 8SVX, raw screens, Cannon Fodder's map tiles, the pictures of Marvin's Marvellous Adventure, and the songs and samples of Richard Joseph's music.

Finished as well: `--guess`, which finds pictures without a header in any game, and AMOS sprites, icons, compressed pictures and samples, with palettes of 32-bit colours.

Next:

- [ ] Remove `marvin.rs`, `tiles.rs` and `raw_screen.rs`, once it is agreed that `--guess` is good enough. It draws 79 of the 80 pictures that they do with the same pixels. The other is entirely black.

Known gaps:

- [ ] What `--guess` does not find: pictures whose palette is only in a program, half-brite pictures, tiles of other sizes than 16 by 16, one byte per pixel, and pictures after a header of unknown size.
- [ ] AMOS files with several banks (`AmBs`), banks at the end of AMOS programs, and music banks.
- [ ] The aircraft of Jetstrike (`Aircraft/*.aaf`). They are run-length coded: a longword with the size, a marker byte, and then bytes, where the marker is followed by a value and a count. The last run can go past the size. What is inside has not been worked out.
- [ ] Sound effects in Richard Joseph's format. They are patterns that no song uses, and only their samples are converted.
- [ ] Draw Cannon Fodder's maps from their tiles.
- [ ] RNC method 2, and PowerPacker files with a password (`PX20`).
- [ ] Palettes for objects 4, 9, 11 and 12 of Marvin's Marvellous Adventure. The number of a sheet does not always lead to its palette: `block04.pal` has none of the colours that objects need, and the others have no file with their number.
- [ ] Songs and instruments on different disks. Only palettes are looked for on other disks.
- [ ] Music in the formats of Sonic Arranger and The Player 4.1.
- [ ] Pictures whose colours change. A game can animate or recolour a picture by changing only its palette. The tool animates the colour cycling of IFF pictures (`CRNG` and `CCRT`), but not these:
  - The `DRNG` ranges of Deluxe Paint IV are not read, and HAM pictures that cycle colours are not animated.
  - Levels of Alien Breed: Tower Assault have a second palette (`ALCM`) for alarms and gas.
- [ ] `ANIM` files.
- [ ] `DOS\6` and `DOS\7`, with long filenames.
- [ ] Other games' own disk formats, such as that of Alien Breed: Tower Assault. For these the tool reports how many tracks it recognised.
- [ ] Test IPF files from the newer SPS encoder. They are read, but only the older CAPS kind has been tried.
