//! Encodings that were once decoded wrongly, checked as formatted text.

use dis68k::output::formatter::{format_instruction, FormatOptions};
use dis68k::{decode_instruction, CpuVariant};

fn text(words: &[u16], cpu: CpuVariant) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let inst = decode_instruction(&bytes, 0, 0, cpu).expect("should decode");
    assert_eq!(
        inst.size_bytes as usize,
        bytes.len(),
        "length of {words:04X?}"
    );
    let out = format_instruction(&inst, &FormatOptions::default());
    format!("{} {}", out.mnemonic, out.operands)
}

#[test]
fn chk_to_d4_is_not_ext() {
    assert_eq!(text(&[0x4980], CpuVariant::M68000), "chk.w d0,d4");
}

#[test]
fn cas_registers_and_sizes() {
    let cpu = CpuVariant::M68020;
    // Extension $0081: compare register D1, update register D2
    assert_eq!(text(&[0x0AD0, 0x0081], cpu), "cas.b d1,d2,(a0)");
    assert_eq!(text(&[0x0CD0, 0x0081], cpu), "cas.w d1,d2,(a0)");
    assert_eq!(text(&[0x0ED0, 0x0081], cpu), "cas.l d1,d2,(a0)");
}

#[test]
fn suppressed_base_registers() {
    let cpu = CpuVariant::M68020;
    assert_eq!(text(&[0x2030, 0x01E0, 4], cpu), "move.l (4,za0),d0");
    assert_eq!(text(&[0x203B, 0x01A0, 4], cpu), "move.l (4,zpc,d0.w),d0");
    assert_eq!(text(&[0x2030, 0x01E1, 4], cpu), "move.l ([4,za0],0),d0");
}

#[test]
fn reserved_extension_words_are_rejected() {
    // Base displacement size 0, bit 3 set, and I/IS 4 are all reserved
    for ext in [0x0100u16, 0x0118, 0x0114, 0x0155] {
        let bytes = [0x20, 0x30, (ext >> 8) as u8, ext as u8, 0, 0, 0, 0];
        let result = decode_instruction(&bytes, 0, 0, CpuVariant::M68020);
        assert!(result.is_err(), "extension ${ext:04X}");
    }
}

#[test]
fn index_scale_needs_a_68020() {
    // Bits 10-9 = 01 (x2); earlier CPUs ignore them
    let words = [0x2030, 0x0204];
    assert_eq!(text(&words, CpuVariant::M68000), "move.l (4,a0,d0.w),d0");
    assert_eq!(text(&words, CpuVariant::M68020), "move.l (4,a0,d0.w*2),d0");
}

#[test]
fn illegal_byte_movea_keeps_its_extension_word() {
    let bytes = [0x10, 0x7C, 0x00, 0x01];
    let inst = decode_instruction(&bytes, 0, 0, CpuVariant::M68000).unwrap();
    assert_eq!(inst.size_bytes, 2);
    assert_eq!(inst.raw_bytes, [0x10, 0x7C]);
}

#[test]
fn data_words_are_not_immediates() {
    assert_eq!(text(&[0xF200], CpuVariant::M68000), "dc.w $F200");
}

#[test]
fn bit_field_width_zero_means_32() {
    assert_eq!(
        text(&[0xE8C0, 0x0000], CpuVariant::M68020),
        "bftst d0{0:32}"
    );
}

#[test]
fn pack_adjustment_is_a_word() {
    assert_eq!(
        text(&[0x8340, 0xFFF0], CpuVariant::M68020),
        "pack.w d0,d1,#$FFF0"
    );
}

#[test]
fn empty_register_list_is_still_an_operand() {
    let cpu = CpuVariant::M68000;
    assert_eq!(text(&[0x4CD2, 0x0000], cpu), "movem.l (a2),#0");
    assert_eq!(text(&[0x48A7, 0x0000], cpu), "movem.w #0,-(sp)");
}
