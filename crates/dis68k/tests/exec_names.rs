//! Which A6 calls a listing names as exec.library functions.

use dis68k::{generate_listing, parse_hunk_file, CpuVariant, ListingOptions, LvoResolver};

const CODE: u32 = 0x3E9;
const DATA: u32 = 0x3EA;
const RELOC32: u32 = 0x3EC;
const END: u32 = 0x3F2;

/// Pack opcode words into longwords.
fn code(words: &[u16]) -> Vec<u32> {
    assert_eq!(words.len() % 2, 0, "code must fill whole longwords");
    words
        .chunks(2)
        .map(|pair| u32::from(pair[0]) << 16 | u32::from(pair[1]))
        .collect()
}

/// Build a file from (type, contents, relocations), and count the calls named
/// in its listing.
fn named_calls(cpu: CpuVariant, hunks: &[(u32, Vec<u32>, &[u32])]) -> usize {
    let count = hunks.len() as u32;
    let mut longs = vec![0x3F3, 0, count, 0, count - 1];
    longs.extend(hunks.iter().map(|(_, contents, _)| contents.len() as u32));
    for (kind, contents, relocations) in hunks {
        longs.extend([*kind, contents.len() as u32]);
        longs.extend(contents);
        if !relocations.is_empty() {
            longs.push(RELOC32);
            longs.extend(*relocations);
            longs.push(0);
        }
        longs.push(END);
    }
    let bytes: Vec<u8> = longs.iter().flat_map(|l| l.to_be_bytes()).collect();
    let file = parse_hunk_file(&bytes).unwrap();
    assert!(file.warnings.is_empty(), "{:?}", file.warnings);

    let options = ListingOptions {
        cpu,
        ..Default::default()
    };
    generate_listing(&file, &options, Some(&LvoResolver::new("exec")))
        .iter()
        .filter(|line| line.text.contains("_LVO"))
        .count()
}

#[test]
fn relocated_offset_4_is_a_variable() {
    let load_and_call = code(&[
        0x2C79, 0x0000, 0x0004, // movea.l $00000004,a6
        0x4EAE, 0xFFE2, //         jsr     -30(a6)
        0x4E75, //                 rts
    ]);
    let cpu = CpuVariant::M68000;
    assert_eq!(named_calls(cpu, &[(CODE, load_and_call.clone(), &[])]), 1);

    // The same bytes, where the operand is dosBase in the data hunk
    let hunks = [
        (CODE, load_and_call, &[1, 1, 2][..]),
        (DATA, vec![0, 0], &[]),
    ];
    assert_eq!(named_calls(cpu, &hunks), 0);
}

/// Load ExecBase and fall into a routine at offset 6, followed by `rest`.
fn shared_routine(rest: &[u16]) -> Vec<u32> {
    let mut words = vec![
        0x2C78, 0x0004, // 00        movea.l 4.w,a6
        0x4E71, //         04        nop
        0x4EAE, 0xFFE2, // 06 sub:   jsr     -30(a6)
        0x4E75, //         0A        rts
    ];
    words.extend(rest);
    code(&words)
}

#[test]
fn routine_entered_from_elsewhere_is_not_named() {
    // Nothing else refers to the routine
    let alone = shared_routine(&[0x2C40, 0x4E75]);
    assert_eq!(named_calls(CpuVariant::M68000, &[(CODE, alone, &[])]), 1);

    // 0C is movea.l d0,a6; the reference to 06 follows at 0E
    let references: [(&str, &[u16]); 5] = [
        ("jsr sub(pc)", &[0x2C40, 0x4EBA, 0xFFF6, 0x4E75]),
        ("jmp sub(pc)", &[0x2C40, 0x4EFA, 0xFFF6, 0x4E75]),
        ("lea sub(pc),a0", &[0x2C40, 0x41FA, 0xFFF6, 0x4E75]),
        ("bsr.l sub", &[0x2C40, 0x61FF, 0xFFFF, 0xFFF6]),
        (
            "jsr (sub.l,pc)",
            &[0x2C40, 0x4EBB, 0x0170, 0xFFFF, 0xFFF6, 0x4E75],
        ),
    ];
    for (name, rest) in references {
        let hunks = [(CODE, shared_routine(rest), &[][..])];
        assert_eq!(named_calls(CpuVariant::M68020, &hunks), 0, "{name}");
    }
}

#[test]
fn routine_with_a_relocated_pointer_is_not_named() {
    let routine = || shared_routine(&[]);
    // A pointer to 06 in a data hunk, then a call from another code hunk
    let pointer = (DATA, vec![0, 6], &[1, 0, 4][..]);
    let call = (CODE, code(&[0x4EB9, 0, 6, 0x4E75]), &[1, 0, 2][..]);
    for source in [pointer, call] {
        let hunks = [(CODE, routine(), &[][..]), source];
        assert_eq!(named_calls(CpuVariant::M68000, &hunks), 0);
    }

    // A pointer to the same offset in a different hunk changes nothing
    let hunks = [(CODE, routine(), &[][..]), (DATA, vec![0, 6], &[1, 1, 4])];
    assert_eq!(named_calls(CpuVariant::M68000, &hunks), 1);
}

#[test]
fn entry_inside_an_instruction_is_not_named() {
    // bra.s to 08, inside move.l #...,d0 at 06
    let words = [
        0x6006, //                 00  bra.s   $08
        0x2C78, 0x0004, //         02  movea.l 4.w,a6
        0x203C, 0x4E71, 0x4E71, // 06  move.l  #$4E714E71,d0
        0x4EAE, 0xFFE2, //         0C  jsr     -30(a6)
        0x4E75, 0x4E71, //         10  rts, nop
    ];
    let count = named_calls(CpuVariant::M68000, &[(CODE, code(&words), &[])]);
    assert_eq!(count, 0);
}
