# AMOS bank formats

AMOS is a BASIC for writing games. Its programs keep pictures and sounds in "banks", and the first letters of a file say which kind it is. The extension does not matter: Jetstrike's banks are called `.aaf`.

The layouts come from the source of [amostools](https://github.com/kyz/amostools) (`dumpamos.c`), and were checked with all the banks of Jetstrike: every one ends exactly where these rules say. All values are big-endian.

## Kinds of file

| Start | Contents |
|-------|----------|
| `AmSp` | Sprites |
| `AmIc` | Icons |
| `AmBk` | Any other bank |
| `AmBs` | Several banks, one after the other. Not read yet |
| `AMOS` | A program, and then `AmBs`. Not read yet |

## Sprites and icons

A word after the four letters is the number of images. Each image is:

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 2 | Width in words |
| 2 | 2 | Height |
| 4 | 2 | Planes |
| 6 | 4 | Hot spot, x and y |
| 10 | | One plane after the other |

An empty image has only these ten bytes. After the last image are 32 colours of 12 bits. Colour 0 is transparent in sprites, but not in icons.

## Other banks

| Offset | Size | Contents |
|--------|------|----------|
| 4 | 2 | Number of the bank |
| 6 | 2 | Kind of memory |
| 8 | 4 | Length from offset 12, in the low 28 bits. The others are flags |
| 12 | 8 | Kind, such as `Pac.Pic.` or `Samples `, filled up with spaces |
| 20 | | Contents |

## Samples

The contents are a word with the number of samples, and then a longword offset for each. Offsets count from the start of the contents: this is what Jetstrike's banks have, but amostools adds two. A sample is a name of 8 letters, the rate as a word, the length in bytes as a longword, and the samples, which are signed.

## Compressed pictures

These are in a `Pac.Pic.` bank, or in a file without one. A header for the screen can come first:

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 4 | `12031990`, `00031990` or `12030090` |
| 4 | 2 | Width of the screen |
| 6 | 2 | Height |
| 20 | 2 | Mode, as for the `BPLCON0` register |
| 22 | 2 | Number of colours |
| 24 | 2 | Planes |
| 26 | 64 | 32 colours of 12 bits |

Then comes the picture:

| Offset | Size | Contents |
|--------|------|----------|
| 0 | 4 | `06071963` or `06070063` |
| 4 | 4 | Position on the screen |
| 8 | 2 | Width in bytes |
| 10 | 2 | Number of bands |
| 12 | 2 | Lines in a band |
| 14 | 2 | Planes |
| 16 | 4 | Offset of the flags, from the start of this header |
| 20 | 4 | Offset of the flags of the flags |
| 24 | | Bytes of the picture |

The bytes are in this order: planes, bands, columns of a byte, and lines. Each has a flag, starting at bit 7. If it is set, go to the next byte of the picture first. Otherwise use the same byte again. The flags are compressed in the same way: before every eighth byte, a flag of the flags says whether to go to the next byte of flags.

## Palettes of 32 bits

Programs for AGA can keep better colours in another file. Jetstrike's `.pal` files have three longwords for each colour, as `SetRGB32` of AmigaOS takes them. Only the first byte of each counts, and the others are 0 or the same byte again. Some files have the longword `000003F2`, the end of a hunk, after the last colour.
