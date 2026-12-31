# Richard Joseph's music format

The music of Cannon Fodder (1993). This comes from the player in the game's program, `FODDERC`. It was checked by running that code in a 68000 interpreter: for every song on the three disks, the output of `amiga-extract` is the same, sample for sample. Both went through the same model of the sound chip, so this says nothing about that model.

All values are big-endian. Offsets in a table are in bytes, and lengths of samples are in words, unless it says otherwise.

## Files

A song file (`.SNG`) starts with `RJP1SMOD`. Seven parts follow, each a longword with its size and then the contents:

| Part | Contents |
|------|----------|
| 0 | Instruments, 32 bytes each |
| 1 | Envelopes, 6 bytes each |
| 2 | Songs, 4 bytes each: the sequence for each voice, or 0 if the voice is silent |
| 3 | Longword offset of each sequence, into part 5 |
| 4 | Longword offset of each pattern, into part 6 |
| 5 | Sequences |
| 6 | Patterns |

An instruments file (`.INS`) starts with `RJP1`. The rest is sample data, and offsets count from there. One instruments file can go with a song file of another name: `WARX4.SNG` uses `WARX1.INS`.

## Instrument

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 4 | Offset of the samples |
| 4 | 4 | Offset of the period modulation, or 0 |
| 8 | 4 | Offset of the volume modulation, or 0 |
| 12 | 2 | Offset of the envelope in part 1 |
| 14 | 2 | Volume, to 64 |
| 16 | 2 | Start, in words |
| 18 | 2 | Length |
| 20 | 2 | Start of the part that repeats, from the same place as offset 16 |
| 22 | 2 | Length of that part |
| 24 | 4 | Period modulation: the word to go back to, and the word to go back from |
| 28 | 4 | The same for volume modulation |

## Sequence

A list of pattern numbers. Zero is special, and depends on the byte after it:

| Byte | Meaning |
|------|---------|
| 0 | The voice stops |
| 1 to `$7F` | Go back that many bytes, counted from this byte |
| `$80` and up | The next byte is the sequence to go to |

## Pattern

| Byte | Meaning |
|------|---------|
| 0 to `$46` | Play a note. This is the offset in bytes of a word in the table of periods below |
| `$80` | End of the pattern. Also sets the duration to 1 |
| `$81` | Release the note |
| `$82 n` | A step takes `n` ticks. It is 6 at the start |
| `$83 n` | Notes and rests take `n` steps |
| `$84 n` | Choose an instrument. 0, or the one already chosen, does nothing |
| `$85 n` | Set the volume |
| `$86 n` and a longword | For `n` ticks, add this 16.16 fixed-point number to the period |
| `$87` | Rest: do nothing for one duration |

Notes, `$81` and `$87` end a step. The others are followed at once by the next command.

A smaller period is a higher note, so each row goes down by nearly an octave.

| Notes | Periods |
|-------|---------|
| 0 to 11 | 453 480 508 538 570 604 640 678 720 762 808 856 |
| 12 to 23 | 226 240 254 269 285 302 320 339 360 381 404 428 |
| 24 to 35 | 113 120 127 135 143 151 160 170 180 190 202 214 |

## Envelope

| Offset | Contents |
|--------|----------|
| 0 | First volume |
| 1 | Volume after the attack |
| 2 | Ticks for the attack |
| 3 | Volume to hold |
| 4 | Ticks to reach it |
| 5 | Ticks to fade out after a release |

## Each tick

The game's copper list causes a software interrupt once for each frame, and that runs the player, so there are 50 ticks a second on a PAL Amiga. For each voice, in this order:

1. If the sound started in the last tick, give the hardware the part that repeats.
2. If a note was read in the last tick, start its sound.
3. If the step is over, read the pattern.
4. Volume: the envelope, then `volume += modulation * volume / 128`, then `volume * instrument volume / 64`. In the tick when a release ends, the volume of the tick before is used again instead of the envelope's.
5. Period: `period - modulation * period / 128`, where the change is halved if it makes the period shorter. Then add the slide.

A note sets the first word of its samples to zero. It starts the envelope and clears the slide, but does not restart the modulation. Only choosing another instrument does that.

Sound effects are patterns that no sequence uses. The game plays them by number.
