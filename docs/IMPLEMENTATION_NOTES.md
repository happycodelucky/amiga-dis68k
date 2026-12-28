# Implementation notes

How the harder parts of dis68k work, and the details of the hunk format and the 68k that are easy to get wrong.

## Hunk parser

### Reading bytes

The parser reads through its own `Cursor<'a>` over `&[u8]`. Avoiding `std::io::Cursor` keeps `std::io` out of the library. All reads are big-endian and return a `HunkError` at the end of the data.

### Hunk type masking

The top bits of a hunk type word are flags: bit 30 is chip memory, bit 31 is fast memory and bit 29 is the advisory flag. Mask the word with `0x1FFFFFFF` (`hunk_ids::ID_MASK`) before comparing it with a hunk type. `HunkType::from_raw()` does this.

```
Raw word: 0x400003E9  (HUNK_CODE with CHIP memory flag)
Masked:   0x000003E9  (HUNK_CODE)
```

### HUNK_RELOC32SHORT alignment

The count, target hunk and offsets are 16-bit values. After the zero count that ends the block, the file is padded to a multiple of 4 bytes. The parser calls `cursor.align_to_longword()` there.

### Quirks of executables

Some IDs mean something different in an executable than in an object file, and real files break the documented layout:

- `0x3F7` (DREL32) means RELOC32SHORT. The V37 loader used the wrong number and linkers followed.
- `0x3FD` (RELRELOC32) uses 16-bit fields, like RELOC32SHORT. This follows amitools; the hunk format wiki gives this ID to ABSRELOC16 instead. In an object file the fields are 32-bit.
- `HUNK_END` may be missing. The next CODE, DATA or BSS starts a new hunk.
- The header's table size can exceed the number of size entries. Read `last - first + 1`.
- Unknown types are skipped as if they were HUNK_DEBUG when bit 29 is set or the ID is above `0x3FE`. Anything else is an error.

### What belongs to which hunk

Relocations, symbols and debug data follow the CODE, DATA or BSS hunk they belong to, so the parser adds them to the last hunk it read (`hunks.last_mut()`). HUNK_NAME is the exception, because it normally comes before the hunk it names. A name found inside a hunk belongs to that hunk only if `HUNK_END` comes before the next CODE, DATA or BSS.

The order in the file is:

```
HUNK_CODE (or DATA or BSS)
  HUNK_RELOC32      (optional, attaches to above)
  HUNK_SYMBOL       (optional)
  HUNK_DEBUG        (optional)
HUNK_END
```

### HUNK_EXT

The top 8 bits of each name-length word are an entry type. Types below 128 are definitions (a name and a value). Types from 128 are references (a name, a count and offsets). The types for common symbols have an extra size word. In an executable the parser skips the block, but has to read its structure to find the end.

### Object files and libraries

`parse_object_file()` in `hunk/object.rs` returns a `HunkFile` for each unit, so the rest of the library treats a unit like a small program. `HunkFile::unit` is `None` for an executable.

- Hunk numbers in relocations count from 0 in each unit.
- A field can be 1, 2 or 4 bytes, and hold an address, a distance from itself (`PcRelative`) or a distance from the data pointer (`DataRelative`).
- In a HUNK_LIB the hunks hold only references. The names of units and everything they define come from HUNK_INDEX.
- A name that is in both HUNK_SYMBOL and HUNK_EXT is listed once.
- An index in which units overlap is an error. Otherwise a small file could make the parser copy the same hunks thousands of times.
- The names taken from an index can be at most 64 times its size in total, because fields can share a name.

[amiga-hunk-format.md](research/amiga-hunk-format.md) describes the layouts and where sources disagree.

## Labels

`disassemble()` works out every row, `Disassembly::lines()` writes them as text, and the CLI can write them as JSON instead. `ListingOptions::ranges` only selects rows: the whole program is always analysed.

A disassembly is made in three passes:

1. `lay_out()` divides each hunk into lines and lists every reference.
2. `Labels::new()` chooses a name for each location.
3. `disassemble()` turns each line of the layout into a row with its labels, operands and comments.

- Addresses are a hunk and an offset (`HunkAddress`), because hunks load at unrelated addresses.
- An absolute address is a reference only if it is relocated. Otherwise it is a fixed location, such as `$DFF096`.
- PC-relative operands count from their own extension word, which is not always at the opcode + 2. In `cmpi.l #1,(d,pc)` the immediate comes first. The decoder records the position in `Instruction::extension_offsets`. A decoder that reads an immediate or a displacement uses `read_immediate()`, which records it. With a plain `read_u16()`, a symbol there makes the instruction look like data.
- PC-relative relocations are relative to the patched longword. With `HUNK_RELRELOC32` the file stores the offset in the target hunk. In `(bd.l,pc)` the longword is 2 bytes after the PC, so those 2 bytes are subtracted. In data these print as `dc.l label-*`.
- In an object file an operand can also name a symbol of another unit (`Target::External`): `jsr _printf`, `move.l (_count+4,a4),d0`. Any field of an operand can be relocated there, even the 8-bit displacement of `bsr.s`, so `operand_field()` finds the position and size of each.
- A 16-bit reference of type 131 is meant for a distance from the field. If the operand cannot use one, as in `jsr (_LVOOpen,a6)`, the symbol is shown as a plain number.
- Reserved memory can hold pointers. The loader relocates the whole allocation, and treats what the file does not store as zero.
- A label is defined only where a line starts. Data is divided at its targets. Code cannot be, so a target inside an instruction prints as `loc_0010+2`, and a symbol there as `name equ loc_0010+2`.
- Relocated pointers can lie outside their hunk. They print relative to its nearest end. A branch outside the hunk prints as a number, because it is probably data.

## Finding code

`trace()` in `analysis/flow.rs` follows the program instead of decoding every word. Anything it does not reach is data.

- Branches and calls are certain. Their targets are code. Of two instructions that overlap, the one found first stays.
- Pointers are only a hint. `lea`, `pea`, immediates, symbols and relocated longwords may lead to code or data. `attempt()` accepts a target only if everything reached from it decodes. Zeros, `illegal`, line-A words, text and branches that leave the hunk count against it.
- Pointers in instructions are tried first, then symbols, starts of hunks and pointers in data. Last comes whatever follows code that stops, which finds functions that nothing calls.
- No instruction starts or ends inside a relocated field, unless the field is one of its operands and has the same size.
- The program starts at the first hunk, if that is a code hunk. Other hunk types become code only if something jumps there.
- An object file has no start. Its exported symbols and the starts of its hunks are tried first, as pointers. A branch to another unit does not count against code.
- The start is followed to its end before any `--entry` address, so a wrong entry cannot hide code that is certain.
- Jump tables hold word offsets from a base (`jmp base(pc,d0.w)` and similar) or `bra` instructions. A table ends at its first target, or where a `cmpi` and `bcc` before the jump limit the index register. If nothing marks the end and the targets lead backwards, the first that leads forwards is taken for the code after the table. Jumps can share a table.
- Failed attempts have a budget of 8 instructions per byte, so a crafted file cannot make the search slow.

## Naming calls and operands

`find_notes()` in `analysis/values.rs` works out what registers and variables hold, and so which library is in A6.

- Bases come from address 4 (ExecBase) and from `OpenLibrary`, `OldOpenLibrary`, `OpenResource` and `OpenDevice` with a known name. A relocated operand of 4 is a variable, not ExecBase.
- In an object file, a variable of another unit with a well-known name, such as `_DOSBase`, holds that library's base. A vector can also be a symbol, as in `jsr (_LVOOpen,a6)`.
- A value must be the same on every path. Where paths disagree it is unknown, and the call is not named.
- Called functions are summarised by what they return in each register, in terms of what it held at the call. Unknown code changes D0, D1, A0, A1 and A6. Library functions change only the first four.
- Variables are read from the previous round. A round records everything the program stores, and the next one uses it. Storing zero does not count, because programs clear a base before and after using it. Writes through unknown pointers are ignored.
- Other units can change an exported variable, so its first value in the file does not count. What the unit itself stores there does.
- `fmovem`, `fsave`, `psave` and `move16` write more than their size says. `wide_store()` gives the number of bytes, or the most it can be.
- A4 is assumed to be shared. If every function whose A4 is known has the same address there, functions reached only through pointers or `--entry` get it too. Many compilers reach variables through A4.
- A jump with a changed stack pointer is treated as unknown code. `exit` in a C program does this.

## 68k instruction decoder

### Finding the instruction

Bits 15-12 of the opcode word divide the instructions into 16 groups. The decoder switches on those bits, then each group's handler checks the rest.

### MOVE's destination is reversed

In MOVE (groups 1-3) the register and mode bits of the destination are the other way round from every other effective address:

```
MOVE: bits 11-9 = dst register, bits 8-6 = dst mode
All other instructions: bits 5-3 = mode, bits 2-0 = register
```

Mixing them up gives output that looks reasonable but is wrong, such as `d0` in place of `(a0)`.

### Two size encodings

Most instructions use 2 bits for the size: `00` is byte, `01` is word and `10` is long. MOVE has its own mapping in bits 13-12: `01` is byte, `11` is word and `10` is long. The group number already includes those bits, so group 1 is byte, 2 is long and 3 is word.

### Addressing mode 7

In mode 7 the register field selects the addressing mode:

| Register | Mode |
|----------|------|
| 0 | Absolute short, (xxx).W |
| 1 | Absolute long, (xxx).L |
| 2 | PC with displacement, d16(PC) |
| 3 | PC with index, d8(PC,Xn) |
| 4 | Immediate, #imm |
| 5-7 | Invalid |

### Byte immediates

A byte immediate still takes a 16-bit extension word. The value is in the low 8 bits and the high 8 are ignored.

### Branch displacements

The PC has moved past the opcode word by the time Bcc, BRA and BSR add the displacement:

```
Target = instruction_address + 2 + displacement
```

A short branch has its displacement in the low byte of the opcode word. If that byte is 0, a 16-bit displacement follows. On the 68020 and later, `0xFF` means that a 32-bit displacement follows.

### ADDQ, SUBQ and shift counts

A 3-bit value of 0 means 8 in ADDQ, SUBQ and immediate shift and rotate counts.

### MOVEM register lists

The order of the register bits depends on the addressing mode:

- For `-(An)`, bit 0 is A7, bit 7 is A0, bit 8 is D7 and bit 15 is D0.
- For every other mode, bit 0 is D0, bit 7 is D7, bit 8 is A0 and bit 15 is A7.

The formatter reverses the bits for `-(An)` before it prints the list.

### A-line and F-line words

Opcodes that start with `$A` have no instructions and cause an exception (line-A). `decode_instruction()` returns them as `TrapA`, and a listing prints them as data.

Those that start with `$F` belong to coprocessors and to the later CPUs. `fpu.rs` decodes the FPU, and `mmu.rs` everything else: the 68851 and the 68030's MMU, and the MMU, cache and `MOVE16` instructions of the 68040 and 68060. Before the 68020 they are data.

- `PFLUSH`, `PFLUSHA`, `PTESTR` and `PTESTW` exist on both the 68030 and the 68040 with different encodings, so `--cpu` changes what these words mean.
- The FPU has no option of its own. FPU instructions decode for every CPU from the 68020 on, although a 68020 or 68030 needs a 68881 or 68882 to run them. `--cpu 68020` also decodes the instructions of the 68851.
- Instructions that the 68040 and 68060 leave to `68040.library` and `68060.library` still decode there, because programs can use them.
- The displacement of `FDBcc` and `PDBcc` counts from the opcode + 4, after the condition word. `Instruction::branch_base()` gives the right address for every branch.

### Which CPUs have an instruction

A later CPU does not have everything that an earlier one has, so `Instruction::cpus` is a set (`CpuSet`), not a minimum. `CpuSet::from(cpu)` means that CPU and every later one.

### Unknown opcodes

Each instruction tells `decode_ea()` which addressing modes it accepts (`EaClass`). Other modes are rejected before any extension word is read.

A word that is not an instruction becomes `Mnemonic::Dc` with `Size::Word`. It always covers exactly 2 bytes, so no bytes disappear from the listing.

## Formatter

- A7 prints as `sp` everywhere, as Amiga assemblers do.
- Hexadecimal numbers start with `$`. Their number of digits follows their size: `$0A`, `$1234`, `$00001000`.
- Control characters in names print as escapes such as `\u{1b}`, so that a crafted file cannot send commands to the terminal.
- Branches print their target, not their displacement: `beq loc_001A`, or `beq $0000001A` without symbols.

## Tests

### Decoder

Most decoder tests give an instruction as raw words and check the result. The encodings come from the M68000 Family Programmer's Reference Manual. For example, `jsr (-552,a6)` is `$4EAE $FDD8`:

- `$4EAE` is JSR with addressing mode 5 (address register with displacement) and register 6 (A6).
- `$FDD8` is -552 as a signed 16-bit number.

### Opcode sweep

`tests/opcode_sweep.rs` decodes all 65,536 first words for all six CPUs, and compares legality, mnemonic and length with a table written separately from the decoder. Keep the two independent. Correct the table from the manual, never from the decoder's output.

`tests/coprocessors.rs` checks the text of FPU, MMU and cache instructions. Their second word has too many values for the sweep.

### Comparison with objdump

`tests/objdump.rs` compares the text and length of instructions with GNU `objdump`, for all six CPUs. It covers every opcode with random extension words, and the second words of FPU, MMU, `movec`, bit field and similar instructions. It is ignored by default, because it needs `objdump` and takes about 20 seconds. CI runs it in a job of its own.

```sh
cargo test -p dis68k --test objdump -- --ignored
```

- Only instructions that both decode are compared. `objdump` accepts many reserved encodings, so it cannot say what is legal. That is what the opcode sweep is for.
- The syntax differs, so both sides are rewritten into one form first. If a change to the formatter fails here, check that rewriting before the decoder.
- `objdump` gets some lengths wrong. `has_wrong_length_in_objdump()` lists those instructions. See the [instruction set notes](research/m68k-instruction-set.md#checking-against-objdump).

### Object files

`tests/objects.rs` builds object files and a library from longwords and names. The layouts come from the linker vlink and the assembler vasm, not from files that an Amiga compiler wrote.

### Fixtures and snapshots

`tests/snapshots.rs` builds `test_startup.exe` and `test_sample.exe` from commented opcode words and compares their full listings with `tests/snapshots/`.

[TASKS.md](TASKS.md) lists the known gaps.
