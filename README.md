# Amiga tools

Command-line tools and Rust libraries for working with Commodore Amiga software:

| Tool | Job |
|------|-----|
| [`amiga-extract`](#amiga-extract) | Copies the files out of ADF and IPF disk images, and converts pictures to PNG, and sounds and music to WAV |
| [`dis68k`](#dis68k) | Disassembles programs |

## Building

```sh
cargo build --release
```

This puts the programs in `target/release`.

## amiga-extract

```text
amiga-extract [OPTIONS] <IMAGE>...

Arguments:
  <IMAGE>...          Disk images to read, in ADF, extended ADF or IPF format

Options:
  -o, --output <DIR>  Where to put the files. Each image gets a directory of its
                      own there (default: extracted)
  -c, --convert       Also convert pictures to PNG, and sounds and music to WAV
  -g, --guess         Also look for pictures in files of unknown formats
  -l, --list          List the files on each disk, and write nothing
  -f, --force         Write into directories that already have files in them
  -h, --help          Print help
  -V, --version       Print version
```

For example, this reads all the disks of a game:

```sh
amiga-extract --convert -o game Disk1.ipf Disk2.ipf Disk3.ipf
```

`game/Disk1/files` then has the files as they are on the first disk, and `game/Disk1/converted` has the results of `--convert`. Give all the disks of a game in one command, and other games separately: if the palette of a picture is not on its own disk, the tool looks for it on the others. If two names differ only in case, the second gets `~2`, because macOS and Windows would treat them as one file.

### Disks

| Format | Notes |
|--------|-------|
| AmigaDOS | OFS and FFS, on double and high density disks. Not `DOS\6` and `DOS\7`, which have long filenames |
| Sensible Software | The format of Cannon Fodder's disks, [described here](docs/research/sensible-disk-format.md) |

Many games do not have a filesystem, or have one of their own. The tool says so when it does not know the format of a disk.

### Conversions

| From | To |
|------|----|
| IFF `ILBM` and `PBM` pictures | PNG. The palette and pixel values are kept, except for HAM and 24-bit pictures, which become RGB. Masks and transparent colours are ignored |
| IFF pictures that cycle colours (`CRNG` and `CCRT`) | Also an animated PNG, called `name-cycle.png`. The loop ends when all colours are back in place, or after two minutes or 600 frames, and sooner for large pictures. HAM pictures are not animated |
| Sensible Software `.RAW` screens | PNG |
| IFF `8SVX` sounds | WAV. If there are several octaves, one file for each |
| Music for Richard Joseph's player (`.SNG` with `.INS`) | A stereo WAV file for each song, and one for each sample at 8287 Hz, which is the note C-2. A song ends when every voice has played all that it has |
| Cannon Fodder's map tiles (`.BLK` with `.pal`) | One PNG with all the tiles, 20 in a row |
| Scenery, objects and pictures of Marvin's Marvellous Adventure (`.fbb64` with `.pal`, and some `.dat`) | PNG |
| AMOS sprites and icons (`AmSp` and `AmIc`) | One PNG for each image. Colour 0 of sprites is transparent |
| AMOS compressed pictures (`Pac.Pic.`) | PNG |
| AMOS samples | One WAV for each |
| Files compressed with RNC ProPack method 1 or PowerPacker (`PP20`, and the header that Marvin's Marvellous Adventure has instead) | Decompressed, and then converted if they are one of the above |

AMOS pictures and sprites have 32 colours of their own. If there is a better palette in a file of 32-bit colours, that is used instead. It must be in the same directory on any of the disks, and have the name of the picture: `Jet.pal`, `Jet.abk.pal` or `Jet00.pal` for `Jet.abk`.

### Guessing

Many games store their pictures without a header, so nothing in the file says that it is a picture. `--guess` looks for these. It works for any game, but it can be wrong, so the results go in a separate directory called `guessed`. `guessed.txt` says how each was drawn:

```text
title.png: title.raw, 320x256, 5 planes one after the other, colours in the file
hut.png: hut.blk, 320x128, 4 planes tile by tile, colours from hills.pal (named together)
```

- The size is the one that makes neighbouring pixels most alike. The width must be a multiple of 16, up to 640 pixels. Files of tiles must have tiles of 16 by 16.
- The palette can be at the start or the end of the file, or in a file of its own on any of the disks. It chooses one with the same name, then one that another file names together with the picture, then one with the same number, and then the one that suits the pixels best.
- If the palette was chosen only by its number or its colours, the picture must be clearer, because compressed files can look like pictures too.
- If a game keeps all its palettes inside its program, nothing is found.

### Library

The `amiga-extract` crate does the same for the contents of an image as `&[u8]`. Like `dis68k`, it has no dependencies, does no file access and builds for WebAssembly. Start with `read_disk`, `convert_files` and `guess_pictures`.

## dis68k

A disassembler for Amiga executables, object files and link libraries. It reads the Amiga hunk format and prints Motorola 68000 assembly, with labels, the names of the OS functions they call, and data kept apart from code.

It handles every CPU from the 68000 to the 68060, with the FPU and MMU. You can use it from the command line or as a Rust library.

### What it does

- Follows the program from its first instruction, through branches, calls and jump tables, to tell code from data.
- Names library calls (`_LVOOpenLibrary` and so on) by working out which library base is in A6. It also names hardware registers.
- Labels everything the program refers to, across hunks, using the program's own symbols where it has them.
- Marks where functions start and lists their callers.
- Prints strings as text and collapses runs of repeated bytes.
- Reads object files and link libraries, and shows the symbols that each unit defines and needs.
- Lists the hunks of a file, with their memory types, relocations and symbols.

### Usage

```text
dis68k [OPTIONS] <input-file>

Arguments:
  <input-file>              Amiga executable, object file or link library

Options:
  -o, --output <file>       Write output to file (default: stdout)
  -c, --cpu <variant>       CPU variant: 68000, 68010, 68020, 68030, 68040, 68060
                            (default: 68000)
      --hunk-info           Show hunk structure info only (no disassembly)
  -u, --unit <name>         Use only this unit of an object file or link library
  -e, --entry <address>     Also look for code at this address. Can be repeated
  -r, --range <range>       Print only this part of the program. Can be repeated
  -s, --symbols <file>      Read names for addresses from a file
      --json                Write JSON instead of a listing
      --no-symbols          Disable labels and OS call names
      --no-hex              Hide hex byte dump column
      --no-line-numbers     Hide line numbers
      --uppercase           Use uppercase mnemonics (MOVE instead of move)
  -v, --verbose             Describe the result on stderr, or list symbols with
                            --hunk-info
  -h, --help                Print help
  -V, --version             Print version
```

#### Examples

To disassemble a program:

```sh
dis68k program.exe
```

For `tests/fixtures/test_startup.exe` this prints:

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

To see the hunks without disassembling them:

```sh
dis68k --hunk-info program.exe
```

For `tests/fixtures/test_sample.exe`:

```text
Amiga Hunk Executable: tests/fixtures/test_sample.exe
Hunks: 3 (first: 0, last: 2)

  Hunk  0: HUNK_CODE        mem=ANY    alloc=    40 bytes  data=    40 bytes
           name: "text"
           relocations: 2 entries -> [hunk_1, hunk_2]
           symbols: 2
  Hunk  1: HUNK_DATA        mem=CHIP   alloc=    32 bytes  data=    32 bytes
           relocations: 1 entries -> [hunk_0]
  Hunk  2: HUNK_BSS         mem=ANY    alloc=    16 bytes  data=     0 bytes
```

Some programs contain code that they never run themselves, such as a boot block that they write to disk. Use `--entry` to decode it, and `--range` to print only that part:

```sh
dis68k --entry BE44 --range BE38-BE96 program.exe
```

Addresses are hexadecimal offsets into hunk 0. For another hunk, put its number and a colon first, as in `1:40`. The end of a range is not included. Leave out the start or the end to reach that end of the hunk.

To use your own names for addresses, list them in a file. They take priority over the program's symbols:

```sh
dis68k --symbols names.txt program.exe
```

```text
; An address and a name on each line
0018 open_failed
1:0040 screen_buffer   # in hunk 1
```

#### Object files and link libraries

These hold one or more units, one for each source file. A listing has all of them, one after the other. `--unit` picks one by name, or by its number in `--hunk-info`:

```sh
dis68k --hunk-info amiga.lib
dis68k --unit printf.o amiga.lib
```

`xdef` and `xref` lines show what a unit defines for others and needs from them. Operands use the names of external symbols, as in `jsr _printf`. `--entry`, `--range` and `--symbols` work on one unit, so they need `--unit` if the file has several.

#### CPUs

Choose the CPU with `--cpu`. The same word can be a different instruction on another CPU, or none. FPU instructions decode from the 68020 on.

#### JSON

`--json` writes the same information for other programs to read. For example, this lists every named library call:

```sh
dis68k --json program.exe | jq -r '.hunks[].rows[] | select(.comments[] | startswith("_LVO")) | "\(.offset) \(.comments[0])"'
```

All offsets and sizes are decimal numbers of bytes. With `--hunk-info`, the hunks have no `rows` or `end_labels`.

| Object | Fields |
|--------|--------|
| Program | `warnings`, `hunks` |
| Object file or library | `units`: each has the fields of a program, and a `name` |
| Hunk | `index`, `type` (`code`, `data` or `bss`), `memory`, `name`, `size`, `stored_size`, `has_debug_data`, `symbols`, `relocations`, `rows`, `end_labels` (labels after the last byte) |
| Row | `offset`, `size`, `kind` (`instruction`, `data`, `text`, `fill` or `reserved`), `bytes` (empty for a fill), `labels`, `inner_symbols` (symbols inside the row), `mnemonic`, `operands`, `comments`, `unnamed_call` (a library call that could not be named), `function` |
| Function, or `null` | `entry`, `address_taken`, `callers` (each a `hunk` and an `offset`) |

Hunks in a unit differ a little. Each of the `symbols` also has `exported`. The `relocations` have a `kind` (`absolute`, `pc_relative` or `data_relative`) and a `width` in bytes instead of `pc_relative`. There are two more fields: `absolute_symbols` (each a `name` and a `value`) and `external_references` (each a `name`, `kind`, `width`, `common_size` and `offsets`).

### Using the library

The `dis68k` crate takes the contents of a file as `&[u8]` and has no dependencies. It does no file or network access, so it also builds for WebAssembly.

```rust,no_run
use dis68k::{parse_hunk_file, decode_instruction, CpuVariant};

// Parse a hunk file
let data = std::fs::read("program.exe").unwrap();
let hunk_file = parse_hunk_file(&data).unwrap();

// Object files and link libraries have a hunk file for each unit
if let Ok(units) = dis68k::parse_object_file(&data) {
    println!("{} units", units.len());
}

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

// Or get each instruction and data item, to print in your own way
let result = dis68k::disassemble(&hunk_file, &options, Some(&dis68k::LvoResolver));
for row in &result.hunks[0].rows {
    println!("{:X} {} {}", row.offset, row.mnemonic, row.operands);
}
```

### Limitations

- Overlay programs are not supported.
- Object files and link libraries have only been tested with files built by hand, not with the output of an Amiga compiler.
- The output is for reading. An assembler will not accept it as it is.

[docs/TASKS.md](docs/TASKS.md) lists the known gaps and what is planned.

## How the code is organised

Each tool is a library in `crates` and a command-line program in a crate that ends in `-cli`.

`amiga-extract` has two main modules. `disk` turns an image into files, and `media` converts them.

`dis68k` has five:

| Module | Job |
|--------|-----|
| `hunk` | Reads the hunk file format. It knows nothing about 68k instructions |
| `m68k` | Decodes instructions. It knows nothing about Amiga files |
| `analysis` | Finds the code, reads jump tables and works out which library each call goes to |
| `symbols` | Chooses names for addresses, library calls and hardware registers |
| `output` | Lays out the program and writes the listing |

[docs/IMPLEMENTATION_NOTES.md](docs/IMPLEMENTATION_NOTES.md) explains how the harder parts work.

## Tests

```sh
cargo test
```

The tests of `amiga-extract` make their own disk images. Those of `dis68k` check every possible opcode word against a separate table of legal instructions, and compare full listings with the files in `tests/snapshots/`. If you change the output on purpose, run `UPDATE_SNAPSHOTS=1 cargo test` and review the diff.

CI also compares the decoder with GNU `objdump`. To do that yourself, install `binutils-m68k-linux-gnu` (Ubuntu) or `m68k-elf-binutils` (Homebrew) and run:

```sh
cargo test -p dis68k --test objdump -- --ignored
```

## References

Notes in this repository:

- [Amiga hunk format](docs/research/amiga-hunk-format.md)
- [68k instruction set](docs/research/m68k-instruction-set.md)
- [Amiga library offsets](docs/research/amiga-system-symbols.md) for exec, dos, intuition and graphics
- [Sensible Software disk format](docs/research/sensible-disk-format.md)

Elsewhere:

- [Motorola M68000 Family Programmer's Reference Manual](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf)
- [MC68020 User's Manual](https://www.nxp.com/docs/en/data-sheet/MC68020UM.pdf)
- [68k.hax.com](http://68k.hax.com/), encodings for each instruction
- [Amiga hunk file format](http://amiga-dev.wikidot.com/file-format:hunk)
- [AmigaDOS Technical Reference Manual](https://archive.org/details/AmigaDOS_Technical_Reference_Manual_1985_Commodore)
- [MC680x0 Reference](https://amigasourcecodepreservation.gitlab.io/mc680x0-reference/), a 68k reference for Amiga programmers
- [resrc4](https://github.com/rolsen74/resrc4), another Amiga disassembler in Rust
- [Musashi](https://github.com/kstenerud/Musashi), a 68k emulator and disassembler in C
