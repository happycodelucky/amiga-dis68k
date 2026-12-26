//! Reads whole disk images through the public functions.

use amiga_extract::{
    convert_files, read_disk, ConversionKind, Disk, DiskError, DiskFormat, EntryKind, Source,
};

mod common;

use common::{big_file, example_volume, extended_adf, ipf, picture, Volume};

/// The paths and contents of a disk, sorted. Directories have no contents.
fn entries(disk: &Disk) -> Vec<(&str, Option<&[u8]>)> {
    let mut entries: Vec<_> = disk
        .entries
        .iter()
        .map(|entry| match &entry.kind {
            EntryKind::File(data) => (entry.path.as_str(), Some(data.as_slice())),
            EntryKind::Directory => (entry.path.as_str(), None),
        })
        .collect();
    entries.sort();
    entries
}

fn check_example(image: &[u8], format: DiskFormat) {
    let disk = read_disk(image).unwrap();
    assert_eq!((disk.format, disk.label.as_str()), (format, "Example"));
    assert_eq!(disk.warnings, [""; 0]);
    let (big, picture) = (big_file(), picture());
    let expected = [
        ("alias", Some(big.as_slice())),
        ("art", None),
        ("art/Dot.iff", Some(&picture)),
        ("art/big", Some(&big)),
        ("art/dot.iff", Some(&picture)),
        ("art/empty", None),
        ("readme", Some(b"hello")),
    ];
    assert!(entries(&disk) == expected);
}

#[test]
fn reads_plain_adf() {
    check_example(&example_volume(false).adf(), DiskFormat::OldFileSystem);
    check_example(&example_volume(true).adf(), DiskFormat::FastFileSystem);
}

#[test]
fn reads_extended_adf() {
    let image = extended_adf(&example_volume(true).adf());
    check_example(&image, DiskFormat::FastFileSystem);
}

#[test]
fn reads_ipf() {
    let image = ipf(&example_volume(false).adf());
    check_example(&image, DiskFormat::OldFileSystem);
}

#[test]
fn ipf_checksums_are_checked() {
    let mut image = ipf(&example_volume(false).adf());
    *image.last_mut().unwrap() ^= 1;
    assert!(matches!(read_disk(&image), Err(DiskError::BadCrc { .. })));
}

#[test]
fn a_directory_loop_ends() {
    let mut volume = Volume::new("Loop", true);
    let directory = volume.directory(None, "a");
    let mut image = volume.adf();
    // Make the directory contain itself, and correct its checksum.
    let block = directory * 512;
    image[block + 24..][..4].copy_from_slice(&(directory as u32).to_be_bytes());
    let sum = &mut image[block + 20..][..4];
    let value = u32::from_be_bytes((&*sum).try_into().unwrap());
    sum.copy_from_slice(&value.wrapping_sub(directory as u32).to_be_bytes());

    let disk = read_disk(&image).unwrap();
    assert_eq!(entries(&disk), [("a", None)]);
    assert_eq!(disk.warnings.len(), 1);
}

#[test]
fn damaged_data_becomes_zeros() {
    let mut volume = Volume::new("Damaged", false);
    let header = volume.file(None, "file", &[7; 1000]);
    let mut image = volume.adf();
    image[(header + 2) * 512 + 100] ^= 1;
    let disk = read_disk(&image).unwrap();
    let expected = [vec![7; 488], vec![0; 488], vec![7; 24]].concat();
    assert_eq!(entries(&disk), [("file", Some(expected.as_slice()))]);
    assert_eq!(disk.warnings, ["file: 1 blocks could not be read"]);
}

#[test]
fn explains_what_it_cannot_read() {
    assert_eq!(read_disk(b"").unwrap_err(), DiskError::UnknownImage);
    assert_eq!(read_disk(b"hello").unwrap_err(), DiskError::UnknownImage);
    // A game that loads its data by itself.
    let blank = vec![0; 901_120];
    let unknown = DiskError::UnknownFilesystem {
        standard_tracks: 160,
        other_tracks: 0,
    };
    assert_eq!(read_disk(&blank).unwrap_err(), unknown);
    assert_eq!(read_disk(&ipf(&blank)).unwrap_err(), unknown);

    let mut long_names = example_volume(true).adf();
    long_names[3] = 7;
    assert_eq!(
        read_disk(&long_names).unwrap_err(),
        DiskError::UnsupportedFilesystem { dos_type: 7 }
    );
}

/// Numbers that look random but are the same each time.
fn numbers() -> impl FnMut() -> usize {
    let mut state = 1u32;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    }
}

#[test]
fn damaged_images_do_not_panic() {
    let volume = example_volume(false).adf();
    let mut next = numbers();
    // Damage the headers of the files, where it does the most harm.
    for _ in 0..100 {
        let mut damaged = volume.clone();
        for _ in 0..200 {
            damaged[880 * 512 + next() % (32 * 512)] = next() as u8;
        }
        let _ = read_disk(&damaged);
    }
    // Damage the list of tracks. Most of these stop before decoding any, which
    // is slow without optimisation.
    let image = extended_adf(&volume);
    for _ in 0..20 {
        let mut damaged = image.clone();
        for _ in 0..20 {
            damaged[10 + next() % (2 + 160 * 12)] = next() as u8;
        }
        let _ = read_disk(&damaged);
        let _ = read_disk(&image[..next() % image.len()]);
    }
    let image = ipf(&volume);
    for length in (0..2000).chain([image.len() - 1]) {
        let _ = read_disk(&image[..length]);
    }
}

#[test]
fn converts_a_picture() {
    let picture = picture();
    let source = Source {
        path: "art/Dot.iff",
        data: &picture,
    };
    let conversion = convert_files(&[source], &[]);
    assert_eq!(conversion.warnings, [""; 0]);
    let [output] = &conversion.outputs[..] else {
        panic!("{} outputs", conversion.outputs.len());
    };
    assert_eq!(output.path, "art/Dot.png");
    assert_eq!(output.kind, ConversionKind::Picture);
    assert!(output.data.starts_with(b"\x89PNG"));
}

/// The same picture, with two colours that change places 30 times in a second.
fn cycling_picture() -> Vec<u8> {
    let mut picture = picture();
    let body = picture.len() - 10;
    picture.splice(body..body, *b"CRNG\0\0\0\x08\0\0\x20\0\0\x01\x00\x01");
    picture
}

#[test]
fn animates_a_picture_that_cycles_colours() {
    let source = Source {
        path: "art/Dot.iff",
        data: &cycling_picture(),
    };
    let conversion = convert_files(&[source], &[]);
    assert_eq!(conversion.warnings, [""; 0]);
    let [still, animation] = &conversion.outputs[..] else {
        panic!("{} outputs", conversion.outputs.len());
    };
    assert_eq!(still.path, "art/Dot.png");
    assert_eq!(still.kind, ConversionKind::Picture);
    assert_eq!(animation.path, "art/Dot-cycle.png");
    assert_eq!(animation.kind, ConversionKind::Animation);
    let frames = animation.data.windows(4).filter(|name| name == b"fcTL");
    assert_eq!(frames.count(), 2);
}

#[test]
fn damaged_pictures_do_not_panic() {
    let pictures = [picture(), cycling_picture()];
    let mut next = numbers();
    for index in 0..4000 {
        let picture = &pictures[index % 2];
        let mut damaged = picture.clone();
        // Not the size, which would only make this slow.
        for _ in 0..3 {
            damaged[24 + next() % (picture.len() - 24)] = next() as u8;
        }
        damaged.truncate(24 + next() % (picture.len() - 23));
        let source = Source {
            path: "x",
            data: &damaged,
        };
        let _ = convert_files(&[source], &[]);
    }
}
