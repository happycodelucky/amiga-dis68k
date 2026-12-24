# Implementation Notes

Technical decisions, gotchas, and patterns discovered during implementation. This document captures knowledge that isn't obvious from reading the code or the research docs.

## Hunk Parser

### Cursor Pattern

The parser uses a custom `Cursor<'a>` struct over `&[u8]` rather than `std::io::Cursor`. This avoids pulling in `std::io` traits, keeping the library portable to `no_std`/WASM. The cursor provides checked big-endian reads that return `HunkError` on bounds violations.

### Hunk Type Masking

The hunk type word carries memory flags in the upper bits. Bit 30 is chip, bit 31 is fast, and bit 29 is an advisory flag. Always mask with `& 0x1FFFFFFF` (`hunk_ids::ID_MASK`) before comparing to hunk type constants. The `HunkType::from_raw()` method handles this.

```
Raw word: 0x400003E9  (HUNK_CODE with CHIP memory flag)
Masked:   0x000003E9  (HUNK_CODE)
```

### HUNK_RELOC32SHORT Alignment

RELOC32SHORT uses 16-bit values for count, target hunk, and offsets. After the terminating zero count, the data must be padded to a longword (4-byte) boundary. The parser calls `cursor.align_to_longword()` after processing.

### Quirks of Executables

Some IDs mean something different in an executable than in an object file, and real files break the documented layout:

- `0x3F7` (DREL32) means RELOC32SHORT. The V37 loader used the wrong number and linkers followed.
- `0x3FD` (RELRELOC32) uses 16-bit fields, like RELOC32SHORT. This follows amitools; the hunk format wiki gives this ID to ABSRELOC16 instead.
- `HUNK_END` may be missing. The next CODE, DATA or BSS starts a new hunk.
- The header's table size can exceed the number of size entries. Read `last - first + 1`.
- Unknown types are skipped as if they were HUNK_DEBUG when bit 29 is set or the ID is above `0x3FE`. Anything else is an error.

### Hunk Metadata Attachment

The file interleaves content hunks (CODE/DATA/BSS) with metadata hunks (RELOC32, SYMBOL, DEBUG). Metadata attaches to the most recently parsed content hunk, except HUNK_NAME, which normally comes before the hunk it names. A name found inside a hunk belongs to it only if `HUNK_END` comes before the next content hunk. The parser uses `hunks.last_mut()` for this. Order within the file is:

```
HUNK_CODE (or DATA or BSS)
  HUNK_RELOC32      (optional, attaches to above)
  HUNK_SYMBOL       (optional)
  HUNK_DEBUG        (optional)
HUNK_END
```

### HUNK_EXT Skipping

HUNK_EXT entries have a different structure from HUNK_SYMBOL — the upper 8 bits of the name-length word encode an entry type that determines what follows. Types < 128 are definitions (name + value), types >= 128 are references (name + count + offsets). The common symbol types (130, 137) add an extra size word. The parser skips HUNK_EXT entirely.

## Labels

`disassemble()` works out every row, `Disassembly::lines()` writes them as text, and the CLI can write them as JSON instead. `ListingOptions::ranges` only selects rows: the whole program is always analysed.

A disassembly is made in three passes:

1. `lay_out()` divides each hunk into lines and lists every reference.
2. `Labels::new()` chooses a name for each location.
3. `disassemble()` turns each line of the layout into a row with its labels, operands and comments.

- **Addresses are a hunk and an offset** (`HunkAddress`), because hunks load at unrelated addresses.
- **An absolute address is a reference only if it is relocated.** Otherwise it is a fixed location, such as `$DFF096`.
- **PC-relative operands count from their own extension word**, not always from the opcode + 2. In `cmpi.l #1,(d,pc)` the immediate comes first. The decoder records the position in `Instruction::extension_offsets`.
- **PC-relative relocations are relative to the patched longword.** With `HUNK_RELRELOC32` the file stores the offset in the target hunk. In `(bd.l,pc)` the longword is 2 bytes after the PC, so those 2 bytes are subtracted. In data these print as `dc.l label-*`.
- **Reserved memory can hold pointers.** The loader relocates the whole allocation, and treats what the file does not store as zero.
- **A label is defined only where a line starts.** Data is divided at its targets. Code cannot be, so a target inside an instruction prints as `loc_0010+2`, and a symbol there as `name equ loc_0010+2`.
- **Relocated pointers can lie outside their hunk.** They print relative to its nearest end. A branch outside the hunk prints as a number, because it is probably data.

## Finding Code

`trace()` in `analysis/flow.rs` follows the program instead of decoding every word. Anything it does not reach is data.

- **Branches and calls are certain.** Their targets are code. Of two instructions that overlap, the one found first stays.
- **Pointers are only a hint.** `lea`, `pea`, immediates, symbols and relocated longwords may lead to code or data. `attempt()` accepts a target only if everything reached from it decodes. Zeros, `illegal`, line-A words, text and branches that leave the hunk count against it.
- **Pointers in instructions are tried first**, then symbols, starts of hunks and pointers in data. Last comes whatever follows code that stops, which finds functions that nothing calls.
- **No instruction starts or ends inside a relocated longword**, unless the longword is one of its operands.
- **The program starts at the first hunk**, if that is a code hunk. Other hunk types become code only if something jumps there.
- **Jump tables** hold word offsets from a base (`jmp base(pc,d0.w)` and similar) or `bra` instructions. A table ends at its first target, or where a `cmpi` and `bcc` before the jump limit the index register. If nothing marks the end and the targets lead backwards, the first that leads forwards is taken for the code after the table. Jumps can share a table.
- **Failed attempts have a budget** of 8 instructions per byte, so a crafted file cannot make the search slow.

## Naming Calls and Operands

`find_notes()` in `analysis/values.rs` works out what registers and variables hold, and so which library is in A6.

- **Bases come from** address 4 (ExecBase) and from `OpenLibrary`, `OldOpenLibrary`, `OpenResource` and `OpenDevice` with a known name. A relocated operand of 4 is a variable, not ExecBase.
- **A value must be the same on every path.** Where paths disagree it is unknown, and the call is not named.
- **Called functions are summarised** by what they return in each register, in terms of what it held at the call. Unknown code changes D0, D1, A0, A1 and A6. Library functions change only the first four.
- **Variables are read from the previous round.** A round records everything the program stores, and the next one uses it. Storing zero does not count, because programs clear a base before and after using it. Writes through unknown pointers are ignored.
- **A4 is assumed to be shared.** If every function whose A4 is known has the same address there, functions reached only through pointers get it too. Many compilers reach variables through A4.
- **A jump with a changed stack pointer** is treated as unknown code. `exit` in a C program does this.

## 68k Instruction Decoder

### Two-Level Dispatch

Bits 15-12 of the opcode word divide instructions into 16 groups (0x0-0xF). The decoder first switches on these 4 bits, then each group handler uses specific bit patterns to identify the instruction. This is faster than scanning a single flat table and keeps each group handler manageable.

### MOVE Destination EA Reversal

The MOVE instruction (groups 1-3) is unique: the **destination** EA field has register and mode bits **reversed** compared to every other instruction:

```
MOVE: bits 11-9 = dst register, bits 8-6 = dst mode
All other instructions: bits 5-3 = mode, bits 2-0 = register
```

This means `decode_ea(dst_mode, dst_reg, ...)` where `dst_mode` comes from bits 8-6 and `dst_reg` from bits 11-9 — the opposite of the source EA field. Getting this wrong produces subtly incorrect disassembly (e.g., confusing `(A0)` with `D0`).

### Size Encoding Variants

There are two common ways sizes are encoded:

1. **Standard 2-bit** (most instructions): `00=byte, 01=word, 10=long`
2. **MOVE encoding**: `01=byte, 11=word, 10=long` (different mapping!)

The MOVE size is encoded in bits 13-12 and decoded by the group dispatcher (group 1=byte, 2=long, 3=word).

### Effective Address Mode 7 Overloading

Mode 7 uses the register field to select among five different addressing modes:

| Register | Mode |
|----------|------|
| 0 | Absolute Short (xxx).W |
| 1 | Absolute Long (xxx).L |
| 2 | PC Displacement d16(PC) |
| 3 | PC Index d8(PC,Xn) |
| 4 | Immediate #imm |
| 5-7 | Invalid (used in 68020+ for some instructions) |

### Immediate Byte Values

When reading a byte-size immediate, the 68k still uses a full 16-bit extension word — the byte value is in the low 8 bits, high 8 bits are ignored. The decoder reads `ctx.read_u16()` and masks with `& 0xFF`.

### Branch Displacement Calculation

For Bcc/BRA/BSR, the displacement is relative to `PC + 2` (the PC has already advanced past the opcode word when the displacement is applied):

```
Target = instruction_address + 2 + displacement
```

For 8-bit displacements (short branches), the value is in the low byte of the opcode word. A value of 0 indicates a 16-bit displacement follows in the next word. On 68020+, a value of 0xFF indicates a 32-bit displacement follows.

### ADDQ/SUBQ Quick Value 0 = 8

When the 3-bit data field in ADDQ/SUBQ is 0, the actual value is 8 (not 0). Same rule applies to shift/rotate count immediates.

### MOVEM Register List Reversal for Predecrement

MOVEM has two register list formats:
- **Normal** (register-to-memory, memory-to-register): bit 0 = D0, ..., bit 7 = D7, bit 8 = A0, ..., bit 15 = A7
- **Predecrement -(An)**: bit 0 = A7, bit 1 = A6, ..., bit 7 = A0, bit 8 = D7, ..., bit 15 = D0

The formatter handles this by detecting predecrement mode and reversing the bits before formatting.

### A-Line and F-Line Traps

Groups 0xA and 0xF are reserved for A-line traps (used by Amiga for system calls via the exception mechanism) and F-line coprocessor instructions (FPU on 68020+). F-line words are emitted as `dc.w` until FPU support exists.

### Unknown Opcodes

Each instruction passes `decode_ea()` the set of addressing modes it accepts (`EaClass`). Other modes are rejected before any extension word is read.

When the decoder can't match an opcode, it returns the word as `Mnemonic::Dc` (data constant) with `Size::Word`. The listing generator also handles `DecodeError` by emitting `dc.w` and advancing 2 bytes, ensuring the decoder never gets stuck. A `dc.w` always covers exactly 2 bytes, so no bytes disappear from the listing.

## Formatter

### A7 Display as SP

Address register 7 is the stack pointer. The formatter displays it as `sp` rather than `a7` in all contexts: `sp`, `(sp)`, `(sp)+`, `-(sp)`, `(disp,sp)`. This matches standard Amiga assembler conventions.

### Hex Prefix Convention

Motorola syntax uses `$` as the hex prefix (not `0x`). Immediate values use `#$XX`, addresses use `$XXXXXXXX`. The formatter scales hex digit count to value magnitude: `$0A` for bytes, `$1234` for words, `$00001000` for longwords.

### Branch Targets as Absolute Addresses

Branch displacements are displayed as absolute target addresses (e.g., `beq $0000001A`) rather than as relative offsets. With symbols enabled, targets inside the hunk get labels such as `loc_001A`.

## Testing Strategy

### Decoder Tests

Each test encodes a known instruction as raw bytes and verifies the decoded `Instruction` fields. Test bytes are derived from:
- Motorola M68000 Programmer's Reference Manual opcode encodings
- Cross-referencing with existing assemblers/disassemblers (vasm, Musashi)

Example: `JSR (-552,A6)` = `0x4EAE 0xFDD8`
- `0x4EAE`: opcode word for JSR with EA mode=5 (address displacement), reg=6 (A6)
- `0xFDD8`: displacement -552 as signed 16-bit = 0xFDD8

### Opcode Sweep

`tests/opcode_sweep.rs` decodes all 65,536 first words for the 68000, 68010, 68020 and 68030 and compares legality, mnemonic and length with a table written separately from the decoder. Keep it independent: correct it from the manual, never from the decoder's output.

### Fixtures and Snapshots

`tests/snapshots.rs` builds `test_startup.exe` and `test_sample.exe` from commented opcode words and compares their full listings with `tests/snapshots/`.

## Known Limitations

See [TASKS.md](TASKS.md). The largest are:

1. **No flow analysis.** The disassembler walks bytes in order, so data inside code hunks is printed as instructions.
2. **Only exec calls are named,** and only where A6 was visibly loaded from address 4.
3. **No FPU, MMU or 68040/68060 instructions.**
4. **HUNK_EXT is skipped.**
