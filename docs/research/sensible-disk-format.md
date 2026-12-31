# Sensible Software disk format

The format of the three Cannon Fodder disks (1993). It comes from the loader in the boot block of disk 1 and was checked against all three disks: every checksum on the 476 tracks is right, and every file can be read.

All values are big-endian.

## Disk

- Disk 1 starts with a standard AmigaDOS track that has the boot block and loader. It has no AmigaDOS filesystem.
- One track has copy protection and no files. It is cylinder 0, head 1.
- All other tracks, to cylinder 79, are in the format below.
- Track numbers have the sides the other way round from AmigaDOS: `track = cylinder * 2 + (1 - head)`.

## Track

A track is one block of 6156 bytes after the sync mark `$4489 $4489`. It is MFM encoded, with all the even bits first and then all the odd bits. AmigaDOS does the opposite.

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 4 | `SOS6` |
| 4 | 4 | Checksum: the sum of all the other longwords |
| 8 | 2 | Varies. Not used by the loader |
| 10 | 2 | Track number |
| 12 | 6144 | 12 sectors of 512 bytes |

## Files

A sector holds 510 bytes of a file. The last two bytes are the track and sector of the next part. The size in the directory says where a file ends.

The directory is track 2. It has 192 entries of 32 bytes:

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 22 | Name, ending in a zero byte |
| 22 | 4 | An address. The loader uses it as the place to load the file |
| 26 | 1 | First track |
| 27 | 1 | First sector |
| 28 | 4 | Size in bytes |

The first entry is for the disk itself. Its name is `Sensi disk`, and the word at offset 26 is the number of files. Entries after that many are left over from deleted files, and their sectors may have been used again.

Names can differ only in case. Disk 1 has both `DISK2.RAW` and `disk2.raw`.

## Contents

| Files | Contents |
|-------|----------|
| `*.lbm` | IFF pictures |
| `*.RAW` | A palette of 16 or 32 words, and then 4 or 5 bitplanes of 320 pixels by 256 or 257 lines, one after another |
| `*.SNG`, `*.INS` | Songs and instruments for Richard Joseph's player. They start with `RJP1`. See `richard-joseph-music.md` |
| `*.pal`, `*.pl8` | Palettes of 16 and 8 words |
| `*.BLK`, `*.map`, `*.spt` | Map tiles, maps, and the positions of things on them |

Files with names in capitals are compressed with RNC ProPack, method 1. So is `disk2.raw`.

## Map tiles

A `.BLK` file has no header. Each tile is 16 by 16 pixels and takes 128 bytes: four bitplanes of 32 bytes, one after another. They look right with 20 tiles in a row, which is the width of the screen they were drawn on. The files whose names end in `BASE` have 240 tiles, and those that end in `SUB` and a digit have 159.

A `.pal` file has 16 colours, each a word of the form `$0RGB`.

A `.map` file starts with the names of the two sets of tiles that it uses, in fields of 16 bytes that end in a zero byte. Whatever follows the zero byte means nothing. `cfed` is at offset 80. Both sets use the palette with the name of the first: a map with `junbase.blk` and `junsub1.blk` uses `junbase.pal`.

Disk 3 has `ICESUB0.BLK`, but no map or palette for it. Those are on disk 2.
