//! Builds disk images. The code under test is not used for this.

#![allow(dead_code)]

const BLOCK: usize = 512;
const SECTORS: usize = 11;
const TRACKS: usize = 160;
const ROOT: usize = 880;

const DIRECTORY: i32 = 2;
const FILE: i32 = -3;
const FILE_LINK: i32 = -4;

/// An AmigaDOS disk.
pub struct Volume {
    data: Vec<u8>,
    next_free: usize,
    fast: bool,
}

impl Volume {
    pub fn new(name: &str, fast: bool) -> Self {
        let mut volume = Volume {
            data: vec![0; TRACKS * SECTORS * BLOCK],
            next_free: ROOT + 1,
            fast,
        };
        volume.data[..4].copy_from_slice(&[b'D', b'O', b'S', fast.into()]);
        volume.write_header(ROOT, name, 1);
        volume
    }

    /// Add a directory to another, and return its block.
    pub fn directory(&mut self, parent: Option<usize>, name: &str) -> usize {
        self.add(parent, name, DIRECTORY)
    }

    pub fn link(&mut self, parent: Option<usize>, name: &str, target: usize) {
        let block = self.add(parent, name, FILE_LINK);
        self.put(block, 468, target as u32);
    }

    pub fn file(&mut self, parent: Option<usize>, name: &str, contents: &[u8]) -> usize {
        let header = self.add(parent, name, FILE);
        self.put(header, 324, contents.len() as u32);
        let size = if self.fast { BLOCK } else { BLOCK - 24 };
        let mut list = header;
        for (index, part) in contents.chunks(size).enumerate() {
            let slot = index % 72;
            if index > 0 && slot == 0 {
                let extension = self.allocate();
                self.put(extension, 0, 16);
                self.put(extension, 508, FILE as u32);
                self.put(list, 504, extension as u32);
                list = extension;
            }
            let block = self.allocate();
            let start = if self.fast { 0 } else { 24 };
            self.data[block * BLOCK + start..][..part.len()].copy_from_slice(part);
            if !self.fast {
                self.put(block, 0, 8);
                self.put(block, 12, part.len() as u32);
            }
            self.put(list, 8, slot as u32 + 1);
            self.put(list, 24 + (71 - slot) * 4, block as u32);
        }
        header
    }

    fn allocate(&mut self) -> usize {
        self.next_free += 1;
        self.next_free - 1
    }

    fn add(&mut self, parent: Option<usize>, name: &str, kind: i32) -> usize {
        let parent = parent.unwrap_or(ROOT);
        let block = self.allocate();
        self.write_header(block, name, kind);
        // Two slots, so that some entries are in chains.
        let slot = 24 + (name.len() % 2) * 4;
        let first = self.get(parent, slot);
        self.put(block, 496, first);
        self.put(parent, slot, block as u32);
        block
    }

    fn write_header(&mut self, block: usize, name: &str, kind: i32) {
        self.put(block, 0, 2);
        self.put(block, 508, kind as u32);
        let start = block * BLOCK + 432;
        self.data[start] = name.len() as u8;
        self.data[start + 1..][..name.len()].copy_from_slice(name.as_bytes());
    }

    fn get(&self, block: usize, offset: usize) -> u32 {
        let start = block * BLOCK + offset;
        u32::from_be_bytes(self.data[start..start + 4].try_into().unwrap())
    }

    fn put(&mut self, block: usize, offset: usize, value: u32) {
        self.data[block * BLOCK + offset..][..4].copy_from_slice(&value.to_be_bytes());
    }

    pub fn adf(mut self) -> Vec<u8> {
        for block in ROOT..self.next_free {
            // FFS data blocks have no checksum.
            if matches!(self.get(block, 0), 2 | 8 | 16) {
                let sum =
                    (0..BLOCK / 4).fold(0u32, |sum, i| sum.wrapping_add(self.get(block, i * 4)));
                self.put(block, 20, sum.wrapping_neg());
            }
        }
        self.data
    }
}

/// The same small disk for several tests.
pub fn example_volume(fast: bool) -> Volume {
    let mut volume = Volume::new("Example", fast);
    volume.file(None, "readme", b"hello");
    let directory = volume.directory(None, "art");
    let inner = volume.directory(Some(directory), "empty");
    assert!(inner > directory);
    volume.file(Some(directory), "Dot.iff", &picture());
    volume.file(Some(directory), "dot.iff", &picture());
    // Long enough to need two extension blocks.
    let big = volume.file(Some(directory), "big", &big_file());
    volume.link(None, "alias", big);
    volume
}

pub fn big_file() -> Vec<u8> {
    (0..80_000u32).map(|i| (i ^ (i >> 8)) as u8).collect()
}

/// An IFF picture of one white pixel.
pub fn picture() -> Vec<u8> {
    let mut file = b"FORM\0\0\0\x36ILBMBMHD\0\0\0\x14\0\x01\0\x01\0\0\0\0\x01\0\0\0".to_vec();
    file.extend([0; 8]);
    file.extend(b"CMAP\0\0\0\x06\0\0\0\xFF\xFF\xFFBODY\0\0\0\x02\x80\0");
    file
}

/// Put sectors in an extended ADF.
pub fn extended_adf(adf: &[u8]) -> Vec<u8> {
    let track_size = SECTORS * BLOCK;
    let mut image = b"UAE-1ADF\0\0".to_vec();
    image.extend((TRACKS as u16).to_be_bytes());
    for _ in 0..TRACKS {
        image.extend([0; 4]);
        image.extend((track_size as u32).to_be_bytes());
        image.extend((track_size as u32 * 8).to_be_bytes());
    }
    image.extend(adf);
    image
}

/// Put sectors in an IPF file.
pub fn ipf(adf: &[u8]) -> Vec<u8> {
    let mut image = Vec::new();
    ipf_record(&mut image, b"CAPS", &[]);
    for (track, data) in adf.chunks(SECTORS * BLOCK).enumerate() {
        let key = track as u32 + 1;
        let mut fields = [0u32; 17];
        fields[0] = track as u32 / 2;
        fields[1] = track as u32 % 2;
        fields[10] = SECTORS as u32;
        fields[13] = key;
        ipf_record(&mut image, b"IMGE", &fields);

        let mut descriptors = Vec::new();
        let mut streams = Vec::new();
        for (number, sector) in data.chunks(BLOCK).enumerate() {
            let offset = SECTORS * 32 + streams.len();
            for value in [544 * 16, 0, 544, 0, 1, 0, 0, offset as u32] {
                descriptors.extend(value.to_be_bytes());
            }
            streams.extend(ipf_sector(track as u8, number as u8, sector));
        }
        let contents = [descriptors, streams].concat();
        let size = contents.len() as u32;
        ipf_record(
            &mut image,
            b"DATA",
            &[size, size * 8, crc32(&contents), key],
        );
        image.extend(contents);
    }
    image
}

fn ipf_record(image: &mut Vec<u8>, name: &[u8; 4], fields: &[u32]) {
    let mut record = name.to_vec();
    record.extend((12 + fields.len() as u32 * 4).to_be_bytes());
    record.extend([0; 4]);
    record.extend(fields.iter().flat_map(|field| field.to_be_bytes()));
    let crc = crc32(&record);
    record[8..12].copy_from_slice(&crc.to_be_bytes());
    image.extend(record);
}

fn ipf_sector(track: u8, number: u8, data: &[u8]) -> Vec<u8> {
    let header = [
        separate(&[0xFF, track, number, SECTORS as u8 - number]),
        separate(&[0; 16]),
    ]
    .concat();
    let contents = separate(data);
    let sums = [&header, &contents].map(|part| separate(&checksum(part)));

    // Two bytes of gap, a sync mark of four and the 540 bytes of the sector.
    let mut stream = vec![
        0x23, 2, 0, 0, 0x21, 4, 0x44, 0x89, 0x44, 0x89, 0x42, 0x02, 0x1C,
    ];
    stream.extend([header, sums.concat(), contents].concat());
    stream.push(0);
    stream
}

/// The odd bits of some data, and then the even ones.
fn separate(data: &[u8]) -> Vec<u8> {
    let mut separated = Vec::new();
    for shift in [1, 0] {
        for pair in data.chunks(2) {
            let value = u16::from_be_bytes([pair[0], pair[1]]) >> shift;
            separated.push((0..8).fold(0, |byte, i| byte | ((value >> (i * 2) & 1) as u8) << i));
        }
    }
    separated
}

/// Only the data bits count, and they are at every other place.
fn checksum(separated: &[u8]) -> [u8; 4] {
    let mut sum = [0u8; 2];
    for pair in separated.chunks(2) {
        sum[0] ^= pair[0];
        sum[1] ^= pair[1];
    }
    let bits = u16::from_be_bytes(sum);
    let spread = (0..16).fold(0u32, |value, i| value | u32::from(bits >> i & 1) << (i * 2));
    spread.to_be_bytes()
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
        })
    })
}
