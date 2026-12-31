//! Finds pictures in files that say nothing about their contents.
//!
//! The pixels of a picture are often the same as those next to them. In the
//! wrong layout, or in a file that is not a picture, they seldom are. So this
//! tries the layouts that fit the size of the file, and compares neighbouring
//! pixels with distant ones.

use std::collections::BTreeSet;
use std::fmt;

use super::picture::{Colour, Picture, Pixels};
use crate::bytes::u16_at;

const TILE: usize = 16;
/// How many tiles to draw next to each other. They fill a screen of 320 pixels.
const TILE_COLUMNS: usize = 20;
/// The widest and highest pictures to look for. Strips of tiles can be higher.
const MAX_ROW: usize = 80;
const MAX_HEIGHT: usize = 1024;
/// Most pictures cost less than 0.6, and sheets of small sprites up to 0.8. The
/// tiles of a dithered landscape cost up to 0.88, and sounds and compressed
/// data more than 0.9.
const MAX_COST: f32 = 0.84;
const MAX_TILES_COST: f32 = 0.89;
/// Less than this and there is too little to compare.
pub const MIN_SIZE: usize = 2048;
/// See [`looks_like_numbers`].
const MIN_BIT_USE: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    /// The planes take turns after each line.
    Lines,
    /// Each plane is complete before the next.
    Planes,
    /// Tiles, one after the other, each with complete planes.
    Tiles,
}

/// How the bits of a picture are arranged. The size of a file is that of its
/// layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Bytes in a line of one plane.
    row: usize,
    height: usize,
    planes: usize,
    order: Order,
}

/// A layout, and how badly it fits: 0 is one flat area, and 1 is noise.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub layout: Layout,
    cost: f32,
    /// The cost, and more for unusual shapes. This is for choosing between
    /// layouts that fit about as well.
    pub rank: f32,
}

impl Fit {
    fn new(layout: Layout, bitmap: &[u8], samples: usize) -> Option<Self> {
        let cost = layout.roughness(bitmap, samples)?;
        let rank = cost + layout.oddness();
        Some(Self { layout, cost, rank })
    }

    /// Could this be a picture?
    fn is_good(&self) -> bool {
        self.cost
            < if self.layout.is_strip() {
                MAX_TILES_COST
            } else {
                MAX_COST
            }
    }
}

impl Layout {
    pub fn planes(&self) -> usize {
        self.planes
    }

    /// A picture as wide as one tile.
    fn is_strip(&self) -> bool {
        self.row == TILE / 8
    }

    fn pixel(&self, bitmap: &[u8], x: usize, y: usize) -> u8 {
        let Self { row, height, .. } = *self;
        let (start, next_plane) = match self.order {
            Order::Lines => (y * row * self.planes, row),
            Order::Planes => (y * row, row * height),
            Order::Tiles => {
                let plane = TILE * row;
                (y / TILE * plane * self.planes + y % TILE * row, plane)
            }
        };
        (0..self.planes).fold(0, |value, plane| {
            let byte = bitmap[start + plane * next_plane + x / 8];
            value | (byte >> (7 - x % 8) & 1) << plane
        })
    }

    /// How little a pixel says about the ones below it and to the right of it,
    /// or `None` if the picture is almost blank.
    ///
    /// Asking whether neighbours are equal is not enough, because in dithered
    /// pictures they differ. But even there only a few colours go together.
    fn roughness(&self, bitmap: &[u8], samples: usize) -> Option<f32> {
        let mut random = Random(1);
        let width = self.row * 8;
        let mut pairs = [(); 4].map(|()| Pairs::new(self.planes));
        for _ in 0..samples {
            let x = random.below(width - 1);
            let mut y = random.below(self.height - 1);
            if self.is_strip() && y % TILE == TILE - 1 {
                y -= 1;
            }
            // Distant pixels are from the same line or column, so that ones
            // which are always blank do not make the rest look better. Dither
            // patterns repeat after two pixels, so the distance must be odd,
            // like that of neighbours.
            let mut far = |from: usize, size: usize| random.below(size / 2) * 2 + (from + 1) % 2;
            let others = [
                (x, y + 1),
                (x, far(y, self.height)),
                (x + 1, y),
                (far(x, width), y),
            ];
            let pixel = self.pixel(bitmap, x, y);
            for (pairs, (x, y)) in pairs.iter_mut().zip(others) {
                pairs.add(pixel, self.pixel(bitmap, x, y));
            }
        }
        let [below, far_below, beside, far_beside] = pairs.map(|pairs| pairs.uncertainty());
        // Less than this and there is next to nothing in the picture.
        let ratio = |near: f32, far: f32| (far > 0.1).then(|| near / far);
        Some((ratio(below, far_below)? + ratio(beside, far_beside)?) / 2.0)
    }

    fn oddness(&self) -> f32 {
        let width = self.row * 8;
        if self.is_strip() {
            return 0.05;
        }
        let shape = if self.height * 4 < width || self.height > width * 2 {
            0.1
        } else {
            0.0
        };
        shape + if self.is_screen() { -0.1 } else { 0.0 }
    }

    /// Does this have the size of an NTSC or PAL screen? Some files have a line
    /// too many.
    pub fn is_screen(&self) -> bool {
        self.row == 40 && [200, 201, 256, 257].contains(&self.height)
    }

    /// Draw the picture. Tiles are arranged in rows.
    pub fn draw(&self, bitmap: &[u8], palette: Vec<Colour>) -> Picture {
        let (width, height) = self.size();
        let data = (0..width * height)
            .map(|index| {
                let (x, y) = (index % width, index / width);
                if !self.is_strip() {
                    return self.pixel(bitmap, x, y);
                }
                let tile = y / TILE * TILE_COLUMNS + x / TILE;
                let y = tile * TILE + y % TILE;
                if y < self.height {
                    self.pixel(bitmap, x % TILE, y)
                } else {
                    0
                }
            })
            .collect();
        Picture {
            width,
            height,
            pixels: Pixels::Indexed { palette, data },
        }
    }

    /// The width and height in pixels as drawn.
    fn size(&self) -> (usize, usize) {
        if self.is_strip() {
            let tiles = self.height.div_ceil(TILE);
            (TILE_COLUMNS * TILE, tiles.div_ceil(TILE_COLUMNS) * TILE)
        } else {
            (self.row * 8, self.height)
        }
    }

    /// How much the colours of neighbouring pixels differ with this palette,
    /// compared with those of distant ones. The right palette makes this low.
    pub fn colour_steps(&self, bitmap: &[u8], palette: &[Colour]) -> f32 {
        let mut random = Random(2);
        let (mut near, mut far) = (0, 1);
        let mut last = 0;
        for _ in 0..4096 {
            let x = random.below(self.row * 8 - 1);
            let y = random.below(self.height);
            let pixels = [x, x + 1].map(|x| self.pixel(bitmap, x, y));
            // Only edges say something about the colours.
            if pixels[0] == pixels[1] {
                continue;
            }
            let step = |a: u8, b: u8| -> u32 {
                let [a, b] = [a, b].map(|value| palette[usize::from(value)]);
                a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(b))).sum()
            };
            near += step(pixels[0], pixels[1]);
            far += step(last, pixels[0]);
            last = pixels[1];
        }
        near as f32 / far as f32
    }
}

/// Counts how often each pair of values occurs.
struct Pairs {
    planes: usize,
    counts: Vec<u32>,
}

impl Pairs {
    fn new(planes: usize) -> Self {
        Self {
            planes,
            counts: vec![0; 1 << (planes * 2)],
        }
    }

    fn add(&mut self, first: u8, second: u8) {
        self.counts[usize::from(first) << self.planes | usize::from(second)] += 1;
    }

    /// How many bits it takes on average to tell the second value if the
    /// first is known: the conditional entropy.
    fn uncertainty(&self) -> f32 {
        let mut total = 0;
        let mut bits = 0.0;
        for row in self.counts.chunks_exact(1 << self.planes) {
            let sum: u32 = row.iter().sum();
            total += sum;
            for &count in row.iter().filter(|&&count| count > 0) {
                bits += count as f32 * (sum as f32 / count as f32).log2();
            }
        }
        bits / total.max(1) as f32
    }
}

/// Find the layout that suits a bitmap best, or return `None` if it does not
/// look like a picture.
pub fn find_layout(bitmap: &[u8], planes: usize) -> Option<Fit> {
    let best_first = |fits: &mut Vec<Fit>| fits.sort_by(|a, b| a.rank.total_cmp(&b.rank));
    let mut fits: Vec<_> = layouts(bitmap.len(), planes)
        .filter_map(|layout| Fit::new(layout, bitmap, 1 << 10))
        .collect();
    best_first(&mut fits);
    // Have a better look at the best ones.
    let mut fits: Vec<_> = (fits.iter().take(8))
        .filter_map(|first| Fit::new(first.layout, bitmap, 1 << 14))
        .filter(Fit::is_good)
        .collect();
    best_first(&mut fits);
    fits.first().copied()
}

/// All the layouts that take up exactly this many bytes.
fn layouts(size: usize, planes: usize) -> impl Iterator<Item = Layout> {
    let rows = (2..=MAX_ROW).step_by(2);
    let orders = [Order::Lines, Order::Planes, Order::Tiles];
    rows.filter(move |row| size.is_multiple_of(row * planes))
        .flat_map(move |row| orders.map(|order| (row, order)))
        .map(move |(row, order)| Layout {
            row,
            height: size / (row * planes),
            planes,
            order,
        })
        .filter(|layout| {
            let is_strip = layout.is_strip();
            let fits_order = match layout.order {
                Order::Lines => true,
                Order::Planes => !is_strip,
                Order::Tiles => is_strip && layout.height.is_multiple_of(TILE),
            };
            fits_order && layout.height >= TILE && (is_strip || layout.height <= MAX_HEIGHT)
        })
}

/// How a palette is stored.
#[derive(Debug, Clone, Copy)]
pub struct PaletteFormat {
    pub planes: usize,
    /// Is each colour two words? The first has the high digits of red, green
    /// and blue, and the second the low ones. Otherwise there is only one.
    pairs: bool,
}

impl PaletteFormat {
    pub const ALL: [Self; 6] = [
        Self::new(4, false),
        Self::new(5, false),
        Self::new(4, true),
        Self::new(5, true),
        Self::new(6, true),
        Self::new(8, true),
    ];

    const fn new(planes: usize, pairs: bool) -> Self {
        Self { planes, pairs }
    }

    /// The number of bytes.
    pub fn size(self) -> usize {
        (if self.pairs { 4 } else { 2 }) << self.planes
    }

    /// Read a palette that takes up all of the data, or return `None` if this
    /// does not look like one.
    pub fn read(self, data: &[u8]) -> Option<Vec<Colour>> {
        let words: Vec<u16> = (0..data.len() / 2)
            .map(|index| u16_at(data, index * 2).filter(|&word| word <= 0x0FFF))
            .collect::<Option<_>>()?;
        let distinct: BTreeSet<_> = words.iter().collect();
        if data.len() != self.size() || distinct.len() * 2 <= 1 << self.planes {
            return None;
        }
        let digits = |word: u16| [8, 4, 0].map(|shift| (word >> shift & 0x0F) as u8);
        let colours = words.chunks_exact(if self.pairs { 2 } else { 1 });
        let colours = colours.map(|words| {
            let high = digits(words[0]);
            let low = digits(words[words.len() - 1]);
            [0, 1, 2].map(|part| high[part] << 4 | low[part])
        });
        Some(colours.collect())
    }
}

/// Is this a table of small numbers? In a picture all bits of a word are used
/// about as much as each other, but small numbers leave the high ones clear.
pub fn looks_like_numbers(data: &[u8]) -> bool {
    let mut used = [0u32; 16];
    for word in data.as_chunks().0 {
        let word = u16::from_be_bytes(*word);
        for (bit, count) in used.iter_mut().enumerate() {
            *count += u32::from(word >> bit & 1);
        }
    }
    let least = used.iter().copied().min().unwrap_or(0);
    let most = used.iter().copied().max().unwrap_or(0);
    least as f32 <= most as f32 * MIN_BIT_USE
}

/// A sequence that is the same every time.
struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as usize % limit.max(1)
    }
}

impl fmt::Display for Layout {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (width, height) = self.size();
        let order = match self.order {
            Order::Lines => "line by line",
            Order::Planes => "one after the other",
            Order::Tiles => "tile by tile",
        };
        write!(f, "{width}x{height}, {} planes {order}", self.planes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Store patches of colour with this layout.
    fn bitmap(layout: Layout) -> Vec<u8> {
        let Layout {
            row,
            height,
            planes,
            order,
        } = layout;
        let mut data = vec![0; row * height * planes];
        for y in 0..height {
            for x in 0..row * 8 {
                let patch = (x / 7 * 31 + y / 5 * 17) as u32;
                let pixel = Random(patch).below(1 << planes);
                for plane in (0..planes).filter(|plane| pixel >> plane & 1 == 1) {
                    let line = match order {
                        Order::Lines => y * planes + plane,
                        Order::Planes => plane * height + y,
                        Order::Tiles => (y / TILE * planes + plane) * TILE + y % TILE,
                    };
                    data[line * row + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        data
    }

    fn layout(row: usize, height: usize, planes: usize, order: Order) -> Layout {
        Layout {
            row,
            height,
            planes,
            order,
        }
    }

    #[test]
    fn finds_layouts() {
        for expected in [
            layout(40, 256, 5, Order::Planes),
            layout(40, 200, 4, Order::Lines),
            layout(18, 111, 4, Order::Lines),
            layout(24, 90, 6, Order::Planes),
            layout(2, 1600, 4, Order::Tiles),
            layout(2, 1600, 4, Order::Lines),
        ] {
            let fit = find_layout(&bitmap(expected), expected.planes);
            assert_eq!(fit.map(|fit| fit.layout), Some(expected));
        }
    }

    #[test]
    fn rejects_noise_and_blank_files() {
        let mut random = Random(3);
        let noise: Vec<u8> = (0..32_000).map(|_| random.below(256) as u8).collect();
        assert!(find_layout(&noise, 4).is_none());
        assert!(find_layout(&[0; 32_000], 4).is_none());
        assert!(find_layout(&[], 4).is_none());
    }

    #[test]
    fn draws_tiles_in_rows() {
        // The last pixel of the second line of the last tile, in planes 0 and
        // 3. That tile is alone in the second row.
        let mut data = vec![0; 21 * 128];
        data[20 * 128 + 3] = 1;
        data[20 * 128 + 3 * 32 + 3] = 1;
        let tiles = layout(2, 21 * TILE, 4, Order::Tiles);
        let picture = tiles.draw(&data, vec![[0; 3]; 16]);
        assert_eq!((picture.width, picture.height), (320, 32));
        let Pixels::Indexed { data, .. } = picture.pixels else {
            panic!("not indexed");
        };
        let position = data.iter().position(|&pixel| pixel != 0);
        assert_eq!(position, Some(17 * 320 + 15));
        assert_eq!(data[17 * 320 + 15], 9);
        assert_eq!(tiles.to_string(), "320x32, 4 planes tile by tile");
    }

    #[test]
    fn reads_palettes() {
        let words = |count: u16| -> Vec<u8> { (0..count).flat_map(u16::to_be_bytes).collect() };
        let single = PaletteFormat::new(4, false);
        assert_eq!(single.read(&words(16)).unwrap()[15], [0, 0, 0xFF]);
        let pairs = PaletteFormat::new(4, true);
        // The words are 0x01E and 0x01F.
        assert_eq!(pairs.read(&words(32)).unwrap()[15], [0, 0x11, 0xEF]);
        // The wrong size, too few colours, and too large a value.
        assert!(single.read(&words(17)).is_none());
        assert!(single.read(&[0; 32]).is_none());
        let mut large = words(16);
        large[0] = 0x10;
        assert!(single.read(&large).is_none());
    }

    #[test]
    fn tells_numbers_from_pictures() {
        let numbers: Vec<u8> = (0..2000u16).flat_map(|n| (n % 300).to_be_bytes()).collect();
        assert!(looks_like_numbers(&numbers));
        assert!(looks_like_numbers(&[]));
        assert!(!looks_like_numbers(&bitmap(layout(
            40,
            200,
            4,
            Order::Lines
        ))));
    }
}
