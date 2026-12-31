# Motorola 68000 family instruction set

- The first 16-bit word of an instruction, the opcode word, holds the operation and the addressing modes.
- Extension words after it hold immediate values, displacements and other details.
- Instructions are 2 to 10 bytes long on the 68000, and up to 22 bytes from the 68020.
- Instructions start at even addresses.
- All values are big-endian.

---

## Instruction encoding

### Opcode word

Bits 15-12 divide the instructions into groups:

| Bits 15-12 | Hex | Instructions |
|------------|-----|---------------------|
| 0000 | 0 | ORI, ANDI, SUBI, ADDI, EORI, CMPI, BTST/BCHG/BCLR/BSET (static bit#), MOVEP, CMP2, CHK2, CAS, CAS2 |
| 0001 | 1 | MOVE.B |
| 0010 | 2 | MOVE.L, MOVEA.L |
| 0011 | 3 | MOVE.W, MOVEA.W |
| 0100 | 4 | Miscellaneous: NEG, NEGX, NOT, CLR, TST, TAS, EXT, SWAP, PEA, LEA, JMP, JSR, MOVEM, CHK, TRAP, LINK, UNLK, MOVE USP, RESET, NOP, STOP, RTE, RTS, TRAPV, RTR, ILLEGAL, MOVEC |
| 0101 | 5 | ADDQ, SUBQ, Scc, DBcc, TRAPcc |
| 0110 | 6 | Bcc, BRA, BSR |
| 0111 | 7 | MOVEQ |
| 1000 | 8 | OR, DIVU, DIVS, SBCD, PACK, UNPK |
| 1001 | 9 | SUB, SUBA, SUBX |
| 1010 | A | (Unassigned / A-line traps) |
| 1011 | B | CMP, CMPA, CMPM, EOR |
| 1100 | C | AND, MULU, MULS, ABCD, EXG |
| 1101 | D | ADD, ADDA, ADDX |
| 1110 | E | Shift/Rotate (ASL, ASR, LSL, LSR, ROL, ROR, ROXL, ROXR), Bit field (68020+) |
| 1111 | F | Coprocessor / F-line (FPU, MMU) |

### Matching instructions

Instructions can be recognised with pairs of a mask and a signature:

```
(opcode & mask) == signature
```

Switch on bits 15-12 first. Within a group, try the masks with the most bits set first, because some instructions use encodings that a wider pattern would also match.

---

## Addressing modes

### Effective address encoding

An effective address takes 6 bits, 3 for the mode and 3 for the register:

| Mode | Register | Addressing Mode | Syntax | Extension Words |
|------|----------|----------------|--------|----------------|
| 000 | 0-7 | Data Register Direct | Dn | 0 |
| 001 | 0-7 | Address Register Direct | An | 0 |
| 010 | 0-7 | Address Register Indirect | (An) | 0 |
| 011 | 0-7 | Address Register Indirect with Postincrement | (An)+ | 0 |
| 100 | 0-7 | Address Register Indirect with Predecrement | -(An) | 0 |
| 101 | 0-7 | Address Register Indirect with Displacement | d16(An) | 1 |
| 110 | 0-7 | Address Register Indirect with Index | d8(An,Xn) | 1+ |
| 111 | 000 | Absolute Short | (xxx).W | 1 |
| 111 | 001 | Absolute Long | (xxx).L | 2 |
| 111 | 010 | PC Relative with Displacement | d16(PC) | 1 |
| 111 | 011 | PC Relative with Index | d8(PC,Xn) | 1+ |
| 111 | 100 | Immediate | #xxx | 1-2 |

### Extension words

- Immediate mode: 1 extension word for byte/word, 2 for longword
- Displacement modes: 1 word for 16-bit signed displacement
- Index modes (basic): 1 word encoding index register, size, and 8-bit signed displacement
- Absolute short: 1 word, sign-extended to 32 bits
- Absolute long: 2 words

### Brief extension word (modes 110 and 111/011)

```
Bit 15:    D/A (0=Data register, 1=Address register)
Bits 14-12: Index register number
Bit 11:    W/L (0=Word index, 1=Long index)
Bits 10-9:  Scale (68020+: 00=x1, 01=x2, 10=x4, 11=x8; always 00 on 68000)
Bit 8:     0 for brief format (68020+: 1 for full extension word)
Bits 7-0:  8-bit signed displacement
```

### Full extension word (68020 and later)

If bit 8 is 1, the extension word has this format:

```
Bit 15:    D/A
Bits 14-12: Index register number
Bit 11:    W/L
Bits 10-9:  Scale (x1, x2, x4, x8)
Bit 8:     1 (full extension word marker)
Bit 7:     BS (Base Register Suppress: 1 = suppress An)
Bit 6:     IS (Index Suppress: 1 = suppress index)
Bits 5-4:  BD Size (00=reserved, 01=null, 10=word, 11=long)
Bit 3:     0
Bits 2-0:  I/IS (Index/Indirect Selection)
```

It gives these addressing modes:

- Base displacement: `(bd,An)` or `(bd,An,Xn)` with word or longword displacement
- Memory indirect, pre-indexed: `([bd,An,Xn],od)`
- Memory indirect, post-indexed: `([bd,An],Xn,od)`

---

## Registers

- D0-D7 are 32-bit data registers, for arithmetic, logic and bit operations. An instruction can use the low byte (`.B`), the low word (`.W`) or the whole register (`.L`).
- A0-A6 are 32-bit address registers. Operations on them are always word or longword.
- A7 is the stack pointer (SP). There are two: the user stack pointer (USP) and the supervisor stack pointer (SSP).
- PC is the program counter. It has 32 bits, of which the 68000 uses 24.

### Status register (SR)

```
Bit 15:   T1 (Trace)
Bit 14:   T0 (Trace - 68020+, reserved on 68000)
Bit 13:   S  (Supervisor/User state)
Bit 12:   M  (Master/Interrupt state - 68020+)
Bits 10-8: I2-I0 (Interrupt mask level 0-7)
Bits 7-5:  Reserved
Bit 4:    X (Extend)
Bit 3:    N (Negative)
Bit 2:    Z (Zero)
Bit 1:    V (Overflow)
Bit 0:    C (Carry)
```

The low byte is the condition code register (CCR), which programs can use in user mode.

---

## Condition codes

Bcc, DBcc, Scc and TRAPcc use these:

| Code | Bits | Mnemonic | Condition | Test |
|------|------|----------|-----------|------|
| 0000 | 0 | T | True | 1 |
| 0001 | 1 | F | False | 0 |
| 0010 | 2 | HI | High | !C & !Z |
| 0011 | 3 | LS | Low or Same | C \| Z |
| 0100 | 4 | CC (HS) | Carry Clear | !C |
| 0101 | 5 | CS (LO) | Carry Set | C |
| 0110 | 6 | NE | Not Equal | !Z |
| 0111 | 7 | EQ | Equal | Z |
| 1000 | 8 | VC | Overflow Clear | !V |
| 1001 | 9 | VS | Overflow Set | V |
| 1010 | A | PL | Plus | !N |
| 1011 | B | MI | Minus | N |
| 1100 | C | GE | Greater or Equal | (N & V) \| (!N & !V) |
| 1101 | D | LT | Less Than | (N & !V) \| (!N & V) |
| 1110 | E | GT | Greater Than | (N & V & !Z) \| (!N & !V & !Z) |
| 1111 | F | LE | Less or Equal | Z \| (N & !V) \| (!N & V) |

---

## Instructions by purpose

### Data movement
- MOVE - Move data between locations
- MOVEA - Move to address register
- MOVEQ - Move quick (8-bit immediate to data register, sign-extended to 32 bits)
- MOVEM - Move multiple registers (save/restore register sets)
- MOVEP - Move peripheral (alternating bytes for 8-bit I/O)
- LEA - Load effective address (compute address into An)
- PEA - Push effective address onto stack
- EXG - Exchange two registers
- SWAP - Swap upper and lower words of a data register

### Arithmetic
- ADD/ADDA/ADDI/ADDQ/ADDX - Addition variants
- SUB/SUBA/SUBI/SUBQ/SUBX - Subtraction variants
- MULS/MULU - Signed/unsigned multiply (16x16->32; 68020+: 32x32->32 or 32x32->64)
- DIVS/DIVU - Signed/unsigned divide (32/16->16q:16r; 68020+: 64/32->32)
- NEG/NEGX - Negate / negate with extend
- EXT - Sign extend (byte->word, word->long; 68020+: byte->long via EXTB.L)
- CLR - Clear (set to zero)
- CMP/CMPA/CMPI/CMPM - Compare variants
- TST - Test (compare against zero)

### Logic
- AND/ANDI - Bitwise AND
- OR/ORI - Bitwise OR
- EOR/EORI - Bitwise Exclusive OR
- NOT - Bitwise complement

### Shifts and rotates
- LSL/LSR - Logical shift left/right (zero fill)
- ASL/ASR - Arithmetic shift left/right (sign-preserving right shift)
- ROL/ROR - Rotate left/right
- ROXL/ROXR - Rotate through extend bit

### Bits
- BTST - Test a bit (sets Z flag)
- BSET - Test and set a bit
- BCLR - Test and clear a bit
- BCHG - Test and change (toggle) a bit

### Binary-coded decimal (BCD)
- ABCD - Add BCD with extend
- SBCD - Subtract BCD with extend
- NBCD - Negate BCD

### Program control
- BRA - Branch always (PC-relative)
- BSR - Branch to subroutine (PC-relative)
- Bcc - Conditional branch (14 conditions)
- DBcc - Decrement and branch (loop primitive)
- JMP - Jump (absolute)
- JSR - Jump to subroutine (absolute)
- RTS - Return from subroutine
- RTE - Return from exception (privileged)
- RTR - Return and restore condition codes
- Scc - Set byte conditionally (0xFF or 0x00)

### System control
- TRAP #n - Software interrupt (vectors 32-47)
- CHK - Check register against bounds (trap on out of range)
- TAS - Test and set (atomic read-modify-write)
- STOP - Halt processor (privileged)
- RESET - Reset external devices (privileged)
- LINK/UNLK - Stack frame management
- MOVE to/from SR - Status register access (privileged for full SR)
- MOVE to/from CCR - Condition code register access
- MOVE USP - User stack pointer access (privileged)
- ILLEGAL - Illegal instruction trap
- NOP - No operation
- TRAPV - Trap on overflow

---

## Differences between CPUs

### 68000
- 16-bit external data bus, 24-bit address bus
- No virtual memory

### 68010
- Virtual memory: an instruction can continue after a page fault
- MOVE from SR is privileged
- New instructions:
  - RTD - Return and deallocate (RTS + adjust stack)
  - MOVEC - Move to/from control register
  - MOVES - Move to/from address space

### 68020
- 32-bit data and address buses
- Instruction cache (256 bytes)
- Coprocessor interface
- New instructions:
  - MULS.L/MULU.L - 32x32->64 multiply
  - DIVS.L/DIVU.L - 64/32->32 divide
  - EXTB.L - Sign extend byte to longword
  - Bit field operations: BFCHG, BFCLR, BFEXTS, BFEXTU, BFFFO, BFINS, BFSET, BFTST
  - CAS/CAS2 - Compare and swap (atomic, for multiprocessing)
  - CHK2/CMP2 - Check/compare against bounds pair
  - PACK/UNPK - BCD pack/unpack
  - TRAPcc - Trap on condition
  - CALLM/RTM - Module call/return (68020 only)
  - LINK.L - Link with 32-bit displacement
- New addressing modes and displacements:
  - Scaled index (x1, x2, x4, x8)
  - Base displacement (word or longword)
  - Memory indirect with pre/post-indexing
  - 32-bit branch displacements

#### Bit field instructions

They are in group E, with bits 7-6 set to 11:
```
Opcode word: 1110_xxxx_11_mmm_rrr
             ^^^^                    Group E
                  ^^^^               Instruction type (bit 11 always set)
                       ^^            Size bits = 11
                          ^^^_^^^    EA mode/register
```

| Instruction | Bits 15-6 | Base Opcode | Has Dn? | Dn is |
|-------------|-----------|-------------|---------|-------|
| BFTST       | 1110_1000_11 | 0xE8C0 | No  | |
| BFEXTU      | 1110_1001_11 | 0xE9C0 | Yes | Destination |
| BFCHG       | 1110_1010_11 | 0xEAC0 | No  | |
| BFEXTS      | 1110_1011_11 | 0xEBC0 | Yes | Destination |
| BFCLR       | 1110_1100_11 | 0xECC0 | No  | |
| BFFFO       | 1110_1101_11 | 0xEDC0 | Yes | Destination |
| BFSET       | 1110_1110_11 | 0xEEC0 | No  | |
| BFINS       | 1110_1111_11 | 0xEFC0 | Yes | Source |

The extension word:
```
Bit 15-12: Dn register (for BFEXTU/BFEXTS/BFFFO/BFINS)
Bit 11:    Do (0=immediate offset, 1=register offset)
Bit 10-6:  Offset (immediate 0-31 or register 0-7 in bits 8-6)
Bit 5:     Dw (0=immediate width, 1=register width)
Bit 4-0:   Width (immediate 0-31, where 0 encodes 32, or register 0-7 in bits 2-0)
```

Shifts and rotates in memory also have bits 7-6 set to 11, but bit 11 is 0 for them.

### 68030
- MMU, and separate data and instruction caches
- Same integer instructions as the 68020, without CALLM and RTM
- Its MMU instructions are some of those of the 68851, plus PMOVEFD and the TT0 and TT1 registers. See [MMU instructions](#mmu-instructions-68851-and-68030)

### 68040
- Built-in FPU. It adds operations that round to single or double, such as FSADD and FDADD, and leaves many of the 68881's to software
- A different MMU with its own instructions. The 68851 and 68030 ones are gone
- New instructions: MOVE16, and CINV and CPUSH for the caches. See [68040 and 68060 instructions](#68040-and-68060-instructions)
- CLR writes once, without reading first

### 68060

- Two integer pipelines and branch prediction
- New instructions: HALT, LPSTOP, PLPA and PULSE. PTEST is gone
- Some instructions are no longer in hardware: MOVEP, CAS2, CHK2, CMP2, and the 64-bit forms of MULU.L, MULS.L, DIVU.L and DIVS.L. They cause an exception, and software emulates them

A later CPU does not have everything that an earlier one has. In dis68k, `CpuSet` holds the CPUs that have an instruction.

On the Amiga, `68040.library` and `68060.library` emulate what those CPUs leave out, so programs can use it. dis68k decodes such instructions for those CPUs too.

### MOVEC control registers

| Code | Register | 68010 | 68020 | 68030 | 68040 | 68060 |
|------|----------|-------|-------|-------|-------|-------|
| 000 | SFC | yes | yes | yes | yes | yes |
| 001 | DFC | yes | yes | yes | yes | yes |
| 002 | CACR | | yes | yes | yes | yes |
| 003 | TC | | | | yes | yes |
| 004, 005 | ITT0, ITT1 | | | | yes | yes |
| 006, 007 | DTT0, DTT1 | | | | yes | yes |
| 008 | BUSCR | | | | | yes |
| 800 | USP | yes | yes | yes | yes | yes |
| 801 | VBR | yes | yes | yes | yes | yes |
| 802 | CAAR | | yes | yes | | |
| 803, 804 | MSP, ISP | | yes | yes | yes | |
| 805 | MMUSR | | | | yes | |
| 806, 807 | URP, SRP | | | | yes | yes |
| 808 | PCR | | | | | yes |

The 68030 reaches its MMU registers with PMOVE instead.

---

## Coprocessor instructions

An opcode word that starts with `1111` (line F) belongs to a coprocessor or to the CPU's own later instructions:

```
1111_ccc_ttt_mmm_rrr
     ^^^               Coprocessor: 0 = MMU (68851, 68030), 1 = FPU
         ^^^           Type
             ^^^_^^^   EA mode/register
```

| Type | Instruction | Second word |
|------|-------------|-------------|
| 000 | General: the second word says what to do | Command |
| 001 | Condition: mode 001 is DBcc, 111/010 is TRAPcc.W, 111/011 is TRAPcc.L, 111/100 is TRAPcc, and other modes are Scc | Condition |
| 010 | Bcc with a 16-bit displacement. The condition is in bits 5-0 | Displacement |
| 011 | Bcc with a 32-bit displacement | Displacement |
| 100 | SAVE: control alterable modes and -(An) | |
| 101 | RESTORE: control modes and (An)+ | |

A displacement counts from the address of the displacement itself. That is the opcode + 2 for Bcc, but the opcode + 4 for DBcc, because the condition word comes first.

---

## FPU instructions

The 68881 and 68882 are coprocessors for the 68020 and 68030. The 68040 and 68060 contain an FPU. The opcode word is `F200` plus the EA for a general instruction, and the top three bits of the second word say which kind it is:

| Bits 15-13 | Instruction |
|------------|-------------|
| 000 | Operation between FPU registers. The EA field must be 0 |
| 010 | Operation with a source in memory or Dn. With format 7 it is FMOVECR |
| 011 | FMOVE from an FPU register |
| 100, 101 | FMOVE or FMOVEM to (100) or from (101) FPCR, FPSR and FPIAR |
| 110, 111 | FMOVEM to (110) or from (111) FP0-FP7 |

`F280 0000` is FNOP: a branch that is never taken.

### Operations (000 and 010)

```
0r0_sss_ddd_ooooooo
 ^                     1: the source is the EA
    ^^^                Source register, or the format of the EA
        ^^^            Destination register
            ^^^^^^^    Operation
```

| Format | Size | Bytes | In Dn |
|--------|------|-------|-------|
| 0 | .L longword | 4 | yes |
| 1 | .S single | 4 | yes |
| 2 | .X extended | 12 | no |
| 3 | .P packed decimal | 12 | no |
| 4 | .W word | 2 | yes |
| 5 | .D double | 8 | no |
| 6 | .B byte | 1 | yes |

An extended number has a sign bit, a 15-bit exponent, 16 unused bits and a 64-bit mantissa that includes the integer bit.

| Bits | Operation | Bits | Operation | Bits | Operation | Bits | Operation |
|------|-----------|------|-----------|------|-----------|------|-----------|
| 00 | FMOVE | 0D | FATANH | 19 | FCOSH | 24 | FSGLDIV |
| 01 | FINT | 0E | FSIN | 1A | FNEG | 25 | FREM |
| 02 | FSINH | 0F | FTAN | 1C | FACOS | 26 | FSCALE |
| 03 | FINTRZ | 10 | FETOX | 1D | FCOS | 27 | FSGLMUL |
| 04 | FSQRT | 11 | FTWOTOX | 1E | FGETEXP | 28 | FSUB |
| 06 | FLOGNP1 | 12 | FTENTOX | 1F | FGETMAN | 30 | FSINCOS (30-37) |
| 08 | FETOXM1 | 14 | FLOGN | 20 | FDIV | 38 | FCMP |
| 09 | FTANH | 15 | FLOG10 | 21 | FMOD | 3A | FTST |
| 0A | FATAN | 16 | FLOG2 | 22 | FADD |  |  |
| 0C | FASIN | 18 | FABS | 23 | FMUL |  |  |

FSINCOS stores two results. Bits 2-0 are the register for the cosine, and the destination field is the one for the sine. FTST has no destination.

The 68040 and 68060 add these. The second letter gives the precision that the result is rounded to:

| Bits | Operation | Bits | Operation | Bits | Operation |
|------|-----------|------|-----------|------|-----------|
| 40 | FSMOVE | 5C | FDABS | 66 | FDADD |
| 41 | FSSQRT | 5E | FDNEG | 67 | FDMUL |
| 44 | FDMOVE | 60 | FSDIV | 68 | FSSUB |
| 45 | FDSQRT | 62 | FSADD | 6C | FDSUB |
| 58 | FSABS | 63 | FSMUL |  |  |
| 5A | FSNEG | 64 | FDDIV |  |  |

### FMOVECR

The second word is `010111_ddd_ooooooo`. The offset selects a constant in the FPU's ROM:

| Offset | Constant | Offset | Constant |
|--------|----------|--------|----------|
| 00 | pi | 30 | ln(2) |
| 0B | log10(2) | 31 | ln(10) |
| 0C | e | 32 | 1 |
| 0D | log2(e) | 33 | 10 |
| 0E | log10(e) | 34-3F | 10 to the power 2, 4, 8, ... 4096 |
| 0F | 0 | | |

### FMOVE to memory (011)

The fields are the same, but the low seven bits are 0 unless the format is packed decimal. Then they are the k-factor, which sets the number of digits:

- Format 3: a signed 7-bit number, written `{#k}`.
- Format 7: a data register in bits 6-4, written `{Dn}`. Bits 3-0 are 0.

### Control registers (100 and 101)

Bit 12 is FPCR, bit 11 is FPSR and bit 10 is FPIAR. Bits 9-0 are 0. Dn is allowed with one register, and An only with FPIAR alone.

### FMOVEM (110 and 111)

```
11d_pr_000_llllllll
  ^                    1: to memory
    ^                  0: the EA is -(An)
     ^                 1: the list is in the data register in bits 6-4
           ^^^^^^^^    List of registers
```

For `-(An)`, bit 0 is FP0. For the other modes, bit 7 is FP0.

### Conditions

There are 32, in bits 4-0. Bit 5 is 0.

| | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|---|
| 00 | F | EQ | OGT | OGE | OLT | OLE | OGL | OR |
| 08 | UN | UEQ | UGT | UGE | ULT | ULE | NE | T |
| 10 | SF | SEQ | GT | GE | LT | LE | GL | GLE |
| 18 | NGLE | NGL | NLE | NLT | NGE | NGT | SNE | ST |

From 10 on, an operand that is not a number causes an exception.

---

## MMU instructions (68851 and 68030)

The 68851 is a coprocessor for the 68020. The 68030 has part of it built in. The opcode word is `F000` plus the EA, and the second word is:

| Second word | Instruction | 68851 | 68030 |
|-------------|-------------|-------|-------|
| `000_ppp_rf_00000000` | PMOVE with TT0 (ppp = 2) or TT1 (3) | | yes |
| `001_000_r0_000fffff` | PLOADR (r = 1) or PLOADW | yes | yes |
| `001_001_00_00000000` | PFLUSHA | yes | yes |
| `001_010_00_00000000` | PVALID VAL,EA | yes | |
| `001_011_00_00000aaa` | PVALID An,EA | yes | |
| `001_100_0m_mmmfffff` | PFLUSH fc,#mask | yes | yes |
| `001_101_0m_mmmfffff` | PFLUSHS fc,#mask | yes | |
| `001_110_0m_mmmfffff` | PFLUSH fc,#mask,EA | yes | yes |
| `001_111_0m_mmmfffff` | PFLUSHS fc,#mask,EA | yes | |
| `010_ppp_rf_00000000` | PMOVE with TC, DRP, SRP, CRP, CAL, VAL, SCC or AC (ppp = 0 to 7) | yes | TC, SRP and CRP |
| `011_ppp_r0_000nnn00` | PMOVE with PSR (0), PCSR (1), BADn (4) or BACn (5) | yes | 0 only, called MMUSR |
| `100_lll_ra_aaafffff` | PTESTR (r = 1) or PTESTW: fc,EA,#level, and An if the first `a` is 1 | yes | yes |
| `101_000_00_00000000` | PFLUSHR EA | yes | |

- `r` in PMOVE is 1 to read the register. `f` is 1 for PMOVEFD, which leaves the address translation cache alone. Only the 68030 has it.
- The mask has four bits on the 68851 and three on the 68030.
- TC, TT0 and TT1 are longwords, the root pointers (DRP, SRP and CRP) are 8 bytes, CAL, VAL and SCC are bytes, and the rest are words.
- The 68030 takes only control alterable modes. For PMOVE, the 68851 takes any mode that fits the register.

The function code (`fffff`) has these forms:

| Bits | Meaning |
|------|---------|
| 00000 | SFC |
| 00001 | DFC |
| 01nnn | Dn |
| 10nnn | A number from 0 to 7 |
| 11nnn | A number from 8 to 15 (68851 only) |

The 68851 also has PBcc, PDBcc, PScc, PTRAPcc, PSAVE and PRESTORE, encoded as described in [Coprocessor instructions](#coprocessor-instructions). The 68030 does not. The 16 conditions are BS, BC, LS, LC, SS, SC, AS, AC, WS, WC, IS, IC, GS, GC, CS and CC, numbered from 0. Each tests one bit of PSR, for set (S) or clear (C).

---

## 68040 and 68060 instructions

| Opcode word | Instruction | 68040 | 68060 |
|-------------|-------------|-------|-------|
| `4AC8` | HALT | | yes |
| `4ACC` | PULSE | | yes |
| `1111_0100_cc_0ss_rrr` | CINVL, CINVP or CINVA | yes | yes |
| `1111_0100_cc_1ss_rrr` | CPUSHL, CPUSHP or CPUSHA | yes | yes |
| `F500` + n | PFLUSHN (An) | yes | yes |
| `F508` + n | PFLUSH (An) | yes | yes |
| `F510` | PFLUSHAN | yes | yes |
| `F518` | PFLUSHA | yes | yes |
| `F548` + n | PTESTW (An) | yes | |
| `F568` + n | PTESTR (An) | yes | |
| `F588` + n | PLPAW (An) | | yes |
| `F5C8` + n | PLPAR (An) | | yes |
| `F600` + n | MOVE16 (An)+,(xxx).L | yes | yes |
| `F608` + n | MOVE16 (xxx).L,(An)+ | yes | yes |
| `F610` + n | MOVE16 (An),(xxx).L | yes | yes |
| `F618` + n | MOVE16 (xxx).L,(An) | yes | yes |
| `F620` + n, `1yyy_0000_0000_0000` | MOVE16 (An)+,(Ay)+ | yes | yes |
| `F800 01C0`, then a word | LPSTOP #status | | yes |

- `cc` selects the caches: 0 is none, 1 is data, 2 is instruction and 3 is both.
- `ss` is what to work on: 1 is a line, 2 is a page and 3 is the whole cache. 0 is illegal.
- PFLUSH and PTEST have the same names as on the 68030, but different encodings. A disassembler has to know the CPU.

### Checking against objdump

`tests/objdump.rs` compares dis68k with GNU `objdump`. Before that test existed, version 2.47 was compared once on 1,667,136 line-F encodings, for the 68020, 68030, 68040 and 68060. Wherever both decode an instruction from a valid encoding, they agree on it, apart from the last point below. The differences are:

- `objdump` accepts some patterns with reserved bits set. dis68k prints these as data.
- `objdump` does not know some valid forms: PFLUSHS with an address, FMOVEM from a PC-relative address, and PFLUSHR with -(An), (An)+ or an immediate.
- `objdump` gets the length wrong for FTRAPcc with an immediate and for PMOVE with an 8-byte immediate.

---

## MOVE encoding

```
Bits 15-14: 00 (MOVE identifier)
Bits 13-12: SIZE (01=byte, 11=word, 10=long)
Bits 11-9:  Destination Register
Bits 8-6:   Destination Mode
Bits 5-3:   Source Mode
Bits 2-0:   Source Register
```

The register and mode of the destination are the other way round from the source. Only MOVE does this.

---

## Instruction length

An instruction is the opcode word plus the extension words of its operands. Work out the addressing modes and operand size from the opcode word, then read the extension words in order.

| Addressing mode | Extension Words |
|---------|----------------|
| Dn, An | 0 |
| (An), (An)+, -(An) | 0 |
| d16(An) | 1 |
| d8(An,Xn) | 1 (brief) or 1-5 (full, 68020+) |
| (xxx).W | 1 |
| (xxx).L | 2 |
| d16(PC) | 1 |
| d8(PC,Xn) | 1 (brief) or 1-5 (full, 68020+) |
| #imm | 1 (byte/word) or 2 (longword) |

---

## References

### Manuals
- [Motorola M68000 Family Programmer's Reference Manual (PDF)](https://www.nxp.com/docs/en/reference-manual/M68000PRM.pdf)
- [MC68000 User's Manual (PDF)](https://www.nxp.com/docs/en/reference-manual/MC68000UM.pdf)
- [M68000PRM on Internet Archive](https://archive.org/details/M68000PRM)

### Opcode tables
- [M68k Opcodes v2.3 (PDF)](http://goldencrystal.free.fr/M68kOpcodes-v2.3.pdf)
- [68000 Instruction Set Summary](https://nguillaumin.github.io/perihelion-m68k-tutorials/appendixes/m68k-instruction-set.txt)

### Tutorials
- [MarkeyJester's 68k Tutorial](https://mrjester.hapisan.com/04_MC68/)
- [The Digital Cat - Motorola 68000 Addressing Modes](https://www.thedigitalcatonline.com/blog/2019/03/04/motorola-68000-addressing-modes/)
- [68000 Assembly - Wikibooks](https://en.wikibooks.org/wiki/68000_Assembly)

### Other implementations
- [Musashi (C)](https://github.com/kstenerud/Musashi) - emulator and disassembler, used in MAME
- [m68000 Rust crate](https://crates.io/crates/m68000) - requires nightly Rust
- [resrc4 (Rust)](https://github.com/rolsen74/resrc4) - Amiga hunk disassembler
- [dis68k (C)](https://github.com/TomHarte/dis68k)
- [m68k-disasm (C)](https://github.com/Oxore/m68k-disasm)
- [BSVC decode.cpp (C++)](https://github.com/BSVC/bsvc/blob/master/src/M68k/sim68000/decode.cpp) - table-driven decoder
