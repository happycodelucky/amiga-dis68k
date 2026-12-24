# Amiga hunk file format

Amiga executables, object files and link libraries use the hunk format. All values are big-endian, and everything in the file is aligned to 4 bytes (a longword).

## File structure

The first longword tells what the file is:

- `0x000003F3` (HUNK_HEADER) starts an executable, also called a load file.
- `0x000003E7` (HUNK_UNIT) starts an object file or library.

### File header (HUNK_HEADER)

In order:

| Size | Description |
|------|-------------|
| 4 bytes | `0x000003F3` |
| variable | Names of resident libraries, ended by a zero longword. Executables normally have none, so this is just the zero |
| 4 bytes | Table size: the number of hunks, including those in overlays |
| 4 bytes | First hunk number (F), normally 0 |
| 4 bytes | Last hunk number (L) |
| 4 bytes each | L - F + 1 hunk sizes |

The hunks follow.

### Hunk sizes

In each size, bits 31-30 are memory flags and the rest is the size in longwords. Multiply by 4 for bytes. If both flags are set, another longword with the memory attributes follows.

### Memory flags

| Flag | Bit | Value | Meaning |
|------|-----|-------|---------|
| HUNKB_ADVISORY | 29 | 0x20000000 | Used in hunk types. See below |
| HUNKB_CHIP | 30 | 0x40000000 | Needs chip memory, which the custom chips can access |
| HUNKB_FAST | 31 | 0x80000000 | Needs fast memory |

Sources disagree on the advisory flag. The AROS `doshunks.h` says that a loader ignores a hunk with this flag if it does not know the type. The hunk format wiki says that loading fails. dis68k skips such hunks.

---

## Hunk types

### Main hunk types

| Hunk Type | Decimal | Hex | Purpose |
|-----------|---------|-----|---------|
| HUNK_UNIT | 999 | 0x3E7 | Unit/module marker (object files) |
| HUNK_NAME | 1000 | 0x3E8 | Name block |
| HUNK_CODE | 1001 | 0x3E9 | Executable code section |
| HUNK_DATA | 1002 | 0x3EA | Initialized data section |
| HUNK_BSS | 1003 | 0x3EB | Uninitialized memory allocation |
| HUNK_RELOC32 | 1004 | 0x3EC | 32-bit absolute relocations |
| HUNK_RELRELOC16 | 1005 | 0x3ED | 16-bit PC-relative relocations |
| HUNK_RELRELOC8 | 1006 | 0x3EE | 8-bit PC-relative relocations |
| HUNK_EXT | 1007 | 0x3EF | External references and definitions |
| HUNK_SYMBOL | 1008 | 0x3F0 | Symbol table |
| HUNK_DEBUG | 1009 | 0x3F1 | Debug information |
| HUNK_END | 1010 | 0x3F2 | End of a hunk. Some executables leave it out |
| HUNK_HEADER | 1011 | 0x3F3 | File header (loadable executables) |

### Other hunk types

| Hunk Type | Decimal | Hex | Purpose |
|-----------|---------|-----|---------|
| HUNK_OVERLAY | 1013 | 0x3F5 | Overlay structure definition |
| HUNK_BREAK | 1014 | 0x3F6 | Overlay break marker |
| HUNK_DREL32 | 1015 | 0x3F7 | 32-bit data-relative relocation |
| HUNK_DREL16 | 1016 | 0x3F8 | 16-bit data-relative relocation |
| HUNK_DREL8 | 1017 | 0x3F9 | 8-bit data-relative relocation |
| HUNK_LIB | 1018 | 0x3FA | Library marker |
| HUNK_INDEX | 1019 | 0x3FB | Index hunk |
| HUNK_RELOC32SHORT | 1020 | 0x3FC | 32-bit relocations (word offsets) |
| HUNK_RELRELOC32 | 1021 | 0x3FD | 32-bit PC-relative relocations |
| HUNK_ABSRELOC16 | 1022 | 0x3FE | 16-bit absolute relocations |

### PowerPC hunk types

| Hunk Type | Decimal | Hex | Purpose |
|-----------|---------|-----|---------|
| HUNK_PPC_CODE | 1257 | 0x4E9 | PowerPC code section |
| HUNK_RELRELOC26 | 1260 | 0x4EC | 26-bit PC-relative (PPC) |

---

## Relocations

### HUNK_RELOC32

The most common kind:

```
Loop:
  Read 32-bit: Number of offsets (N)
  If N == 0: End of relocation block
  Read 32-bit: Target hunk number
  Read N x 32-bit values: Offsets within current hunk
  Repeat loop
```

The loader adds the address of the target hunk to the 32-bit value at each offset. Hunks can then load anywhere and still refer to each other.

### HUNK_RELOC32SHORT

The same as HUNK_RELOC32, but the count, target hunk and offsets are 16-bit. The block is padded to a longword at the end.

### HUNK_RELRELOC32

The same, but PC-relative: the loader stores the distance to the target instead of its address. In executables the count, target hunk and offsets are 16-bit.

### HUNK_DREL32, HUNK_DREL16, HUNK_DREL8

Data-relative relocations, for object files. In an executable, the ID of HUNK_DREL32 (`0x3F7`) means HUNK_RELOC32SHORT.

---

## Symbol tables

### HUNK_SYMBOL

```
Loop:
  Read 32-bit: Name length in longwords (N)
  If N == 0: End of symbol block
  Read N x 4 bytes: Symbol name (null-padded to longword boundary)
  Read 32-bit: Symbol value/offset
  Repeat
```

### HUNK_EXT

Holds both definitions and references, for the linker. The top 8 bits of the name-length word give the type of each entry.

| Type | Value | Purpose |
|------|-------|---------|
| EXT_SYMB | 0 | Symbol table entry |
| EXT_DEF | 1 | Relocatable definition |
| EXT_ABS | 2 | Absolute definition |
| EXT_ABSREF32 | 129 | 32-bit absolute reference |
| EXT_RELREF32 | 136 | 32-bit PC-relative reference |
| EXT_ABSREF16 | 138 | 16-bit absolute reference |
| EXT_RELREF16 | 131 | 16-bit PC-relative reference |
| EXT_ABSREF8 | 139 | 8-bit absolute reference |
| EXT_RELREF8 | 132 | 8-bit PC-relative reference |
| EXT_ABSCOMMON | 130 | 32-bit common symbol (absolute) |
| EXT_RELCOMMON | 137 | 32-bit common symbol (relative) |
| EXT_DEXT32 | 133 | 32-bit data extension |
| EXT_DEXT16 | 134 | 16-bit data extension |
| EXT_DEXT8 | 135 | 8-bit data extension |
| EXT_RELREF26 | 229 | 26-bit PC-relative (PowerPC) |

---

## Debug information

```
Read 32-bit: Size in longwords (N)
Read N x 4 bytes: Debug data
```

Two common formats are:

- `LINE`: a file name, and an offset for each line number.
- `HCLN`: HiSoft Compressed Line Numbers, written by Devpac. Each number takes 1, 2 or 4 bytes.

According to the hunk format wiki, dos.library has treated every hunk with an ID above HUNK_ABSRELOC16 as a debug hunk since v31.

---

## Overlays

An overlay program saves memory by loading parts of itself only when it needs them. HUNK_OVERLAY holds:

1. The tree size: the height plus 1.
2. Tree pointers: which overlay node is loaded at each level.
3. A zero longword.
4. The overlay table, with 8 longwords for each reference.

Each entry in the overlay table has:

| Field | Purpose |
|-------|---------|
| FILE_POSITION | Byte offset to module's HUNK_HEADER from file start |
| RESERVED (x2) | Unused, keep zero |
| OVERLAY_LEVEL | Tree depth (0 = root) |
| ORDINATE | Unique identifier within level |
| INITIAL_HUNK | First hunk number for module |
| SYMBOL_HUNK | Hunk containing referenced symbol |
| SYMBOL_OFFSET | Offset within hunk (add 4 for actual address) |

FILE_POSITION is an offset in the file, so overlay programs cannot be crunched.

---

## Reading an executable

1. Check that the first longword is `0x000003F3`.
2. Skip the resident library names, up to the zero longword.
3. Read the table size, first hunk and last hunk.
4. Read `last - first + 1` sizes. The table size can be larger, in overlay files.
5. For each hunk, read the type, mask it with `0x1FFFFFFF`, and then:
   - `HUNK_CODE`, `HUNK_DATA`: read a size, then that many longwords.
   - `HUNK_BSS`: read a size. No data follows.
   - `HUNK_RELOC32`: read groups of a count, a target hunk and offsets, until the count is 0.
   - `HUNK_SYMBOL`: read groups of a name length, a name and a value, until the length is 0.
   - `HUNK_DEBUG`: read a size and skip that many longwords.
   - `HUNK_END`: finish the hunk. If it is missing, the next CODE, DATA or BSS starts a new one.

The size in the header is what the loader allocates. It can be larger than the data in the file, and the rest is zero.

---

## References

- [Amiga Hunk - Wikipedia](https://en.wikipedia.org/wiki/Amiga_Hunk)
- [Hunk File Format - Amiga Development](http://amiga-dev.wikidot.com/file-format:hunk)
- [AmigaDOS Technical Reference Manual (Internet Archive)](https://archive.org/details/AmigaDOS_Technical_Reference_Manual_1985_Commodore)
- [AmigaHunkParser (C)](https://github.com/emoon/AmigaHunkParser)
- [amitools (Python)](https://github.com/cnvogelg/amitools/blob/master/amitools/binfmt/hunk/Hunk.py)
- [vasm output_hunk.h](https://github.com/Leffmann/vasm/blob/master/output_hunk.h)
- [resrc4 (Rust Amiga disassembler)](https://github.com/rolsen74/resrc4)
