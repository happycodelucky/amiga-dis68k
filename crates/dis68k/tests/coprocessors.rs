//! FPU, MMU and cache instructions, with encodings from the Programmer's
//! Reference Manual that GNU objdump reads the same way.

use dis68k::output::formatter::{format_instruction, FormatOptions};
use dis68k::{decode_instruction, CpuVariant, Mnemonic};
use CpuVariant::{M68020, M68030, M68040, M68060};

/// The text of an instruction that takes up all of `words`, or `None` if they
/// start with data.
fn text(words: &[u16], cpu: CpuVariant) -> Option<String> {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let inst = decode_instruction(&bytes, 0, 0x1000, cpu).ok()?;
    if inst.mnemonic == Mnemonic::Dc {
        return None;
    }
    assert_eq!(usize::from(inst.size_bytes), bytes.len(), "{words:04X?}");
    let formatted = format_instruction(&inst, &FormatOptions::default());
    Some(
        format!("{} {}", formatted.mnemonic, formatted.operands)
            .trim_end()
            .to_string(),
    )
}

/// Check instructions on the CPUs that have them, and that they are data on
/// the others.
fn check(cpus: &[CpuVariant], cases: &[(&[u16], &str)]) {
    for (words, expected) in cases {
        for cpu in CpuVariant::ALL {
            let wanted = cpus.contains(&cpu).then_some(*expected);
            assert_eq!(text(words, cpu).as_deref(), wanted, "{words:04X?} on {cpu}");
        }
    }
}

#[test]
fn fpu_calculations() {
    check(
        &[M68020, M68030, M68040, M68060],
        &[
            (&[0xF200, 0x050E], "fsin.x fp1,fp2"),
            // One operand if source and destination are the same
            (&[0xF200, 0x0D9A], "fneg.x fp3"),
            (&[0xF200, 0x0000], "fmove.x fp0,fp0"),
            (&[0xF200, 0x0422], "fadd.x fp1,fp0"),
            (&[0xF200, 0x0022], "fadd.x fp0,fp0"),
            (&[0xF200, 0x043A], "ftst.x fp1"),
            // The low bits are the register for the cosine
            (&[0xF200, 0x05B2], "fsincos.x fp1,fp2:fp3"),
            (&[0xF201, 0x4080], "fmove.l d1,fp1"),
            (&[0xF201, 0x4480], "fmove.s d1,fp1"),
            (&[0xF22E, 0x5438, 0xFFF8], "fcmp.d (-8,a6),fp0"),
            (&[0xF23C, 0x5823, 0x0002], "fmul.b #$02,fp0"),
            (&[0xF23C, 0x4422, 0x3F80, 0x0000], "fadd.s #$3F800000,fp0"),
            (
                &[0xF23C, 0x5422, 0x3FF8, 0, 0, 0],
                "fadd.d #$3FF8000000000000,fp0",
            ),
            (
                &[0xF23C, 0x4822, 0x3FFF, 0, 0x8000, 0, 0, 0],
                "fadd.x #$3FFF00008000000000000000,fp0",
            ),
            (&[0xF200, 0x5C8F], "fmovecr.x #15,fp1"),
        ],
    );
    check(
        &[M68040, M68060],
        &[
            (&[0xF200, 0x0562], "fsadd.x fp1,fp2"),
            (&[0xF210, 0x5444], "fdmove.d (a0),fp0"),
        ],
    );
}

#[test]
fn fpu_moves() {
    check(
        &[M68020, M68030, M68040, M68060],
        &[
            (&[0xF200, 0x6080], "fmove.l fp1,d0"),
            (&[0xF227, 0x7400], "fmove.d fp0,-(sp)"),
            (&[0xF210, 0x6C11], "fmove.p fp0,(a0){#17}"),
            (&[0xF210, 0x6C7F], "fmove.p fp0,(a0){#-1}"),
            (&[0xF210, 0x7C10], "fmove.p fp0,(a0){d1}"),
            // The list is in reverse only for -(An)
            (&[0xF227, 0xE087], "fmovem.x fp0-fp2/fp7,-(sp)"),
            (&[0xF21F, 0xD0E1], "fmovem.x (sp)+,fp0-fp2/fp7"),
            (&[0xF227, 0xE830], "fmovem.x d3,-(sp)"),
            (&[0xF23A, 0xD0C0, 0x0010], "fmovem.x (16,pc),fp0-fp1"),
            (&[0xF227, 0xB800], "fmovem.l fpcr/fpsr,-(sp)"),
            (&[0xF200, 0xB000], "fmove.l fpcr,d0"),
            (&[0xF208, 0x8400], "fmove.l a0,fpiar"),
            (&[0xF23C, 0x9000, 0, 0x0010], "fmove.l #$10,fpcr"),
            (&[0xF327], "fsave -(sp)"),
            (&[0xF35F], "frestore (sp)+"),
        ],
    );
}

#[test]
fn fpu_conditions() {
    check(
        &[M68020, M68030, M68040, M68060],
        &[
            // Displacements count from their own address
            (&[0xF281, 0xFFFE], "fbeq $00001000"),
            (&[0xF2CE, 0x0000, 0x0010], "fbne $00001012"),
            (&[0xF248, 0x000E, 0xFFFC], "fdbne d0,$00001000"),
            (&[0xF241, 0x000F], "fst.b d1"),
            (&[0xF27A, 0x0003, 0x0005], "ftrapoge.w #$05"),
            (&[0xF27B, 0x0001, 0, 0x0005], "ftrapeq.l #$05"),
            (&[0xF27C, 0x001F], "ftrapst"),
            (&[0xF280, 0x0000], "fnop"),
            (&[0xF280, 0x0002], "fbf $00001004"),
        ],
    );
}

#[test]
fn mmu_of_the_68030_and_68851() {
    check(
        &[M68020, M68030],
        &[
            (&[0xF010, 0x4200], "pmove.l tc,(a0)"),
            (&[0xF010, 0x4C00], "pmove.d (a0),crp"),
            (&[0xF000, 0x2400], "pflusha"),
            (&[0xF000, 0x3091], "pflush #1,#4"),
            (&[0xF010, 0x3891], "pflush #1,#4,(a0)"),
            (&[0xF010, 0x2009], "ploadw d1,(a0)"),
            (&[0xF010, 0x2201], "ploadr dfc,(a0)"),
            (&[0xF010, 0x9F31], "ptestr #1,(a0),#7,a1"),
            (&[0xF010, 0x8000], "ptestw sfc,(a0),#0"),
        ],
    );
    check(
        &[M68030],
        &[
            (&[0xF010, 0x0900], "pmovefd.l (a0),tt0"),
            (&[0xF010, 0x0E00], "pmove.l tt1,(a0)"),
        ],
    );
    check(
        &[M68020],
        &[
            (&[0xF000, 0x4200], "pmove.l tc,d0"),
            (&[0xF000, 0x7008], "pmove.w d0,bad2"),
            (&[0xF010, 0x2C01], "pvalid.l a1,(a0)"),
            (&[0xF010, 0x2800], "pvalid.l val,(a0)"),
            (&[0xF010, 0xA000], "pflushr.d (a0)"),
            (&[0xF010, 0x3D91], "pflushs #1,#12,(a0)"),
            (&[0xF083, 0xFFFE], "pblc $00001000"),
            (&[0xF048, 0x000E, 0xFFFC], "pdbcs d0,$00001000"),
            (&[0xF041, 0x0001], "psbc.b d1"),
            (&[0xF07C, 0x0004], "ptrapss"),
            (&[0xF127], "psave -(sp)"),
            (&[0xF15F], "prestore (sp)+"),
        ],
    );
    // One register with two names
    assert_eq!(
        text(&[0xF010, 0x6200], M68030).unwrap(),
        "pmove.w mmusr,(a0)"
    );
    assert_eq!(text(&[0xF010, 0x6200], M68020).unwrap(), "pmove.w psr,(a0)");
}

#[test]
fn mmu_and_caches_of_the_68040_and_68060() {
    check(
        &[M68040, M68060],
        &[
            (&[0xF468], "cpushl dc,(a0)"),
            (&[0xF4F8], "cpusha bc"),
            (&[0xF491], "cinvp ic,(a1)"),
            (&[0xF500], "pflushn (a0)"),
            (&[0xF508], "pflush (a0)"),
            (&[0xF510], "pflushan"),
            (&[0xF518], "pflusha"),
            (&[0xF620, 0x9000], "move16 (a0)+,(a1)+"),
            (&[0xF600, 0, 0x1000], "move16 (a0)+,$00001000"),
            (&[0xF618, 0, 0x1000], "move16 $00001000,(a0)"),
            (&[0x4E7A, 0x0004], "movec.l itt0,d0"),
            (&[0x4E7A, 0x0806], "movec.l urp,d0"),
        ],
    );
    check(
        &[M68040],
        &[
            (&[0xF549], "ptestw (a1)"),
            (&[0xF568], "ptestr (a0)"),
            (&[0x4E7A, 0x0805], "movec.l mmusr,d0"),
        ],
    );
    check(
        &[M68060],
        &[
            (&[0xF5C8], "plpar (a0)"),
            (&[0xF589], "plpaw (a1)"),
            (&[0xF800, 0x01C0, 0x2000], "lpstop #$2000"),
            (&[0x4AC8], "halt"),
            (&[0x4ACC], "pulse"),
            (&[0x4E7A, 0x0008], "movec.l buscr,d0"),
            (&[0x4E7A, 0x0808], "movec.l pcr,d0"),
        ],
    );
}

#[test]
fn control_registers_that_were_dropped() {
    check(&[M68020, M68030], &[(&[0x4E7A, 0x0802], "movec.l caar,d0")]);
    check(
        &[M68020, M68030, M68040],
        &[(&[0x4E7A, 0x0803], "movec.l msp,d0")],
    );
}

/// Bits that the manual reserves, and operands that do not fit.
#[test]
fn invalid_encodings_are_data() {
    let cases: &[&[u16]] = &[
        &[0xF201, 0x0001],         // fint.x fp0 with an EA
        &[0xF200, 0x4800],         // fmove.x d0,fp0
        &[0xF208, 0x4000],         // fmove.l a0,fp0
        &[0xF200, 0x0005],         // no such operation
        &[0xF200, 0x6001],         // fmove.l fp0,d0 with a k-factor
        &[0xF200, 0x8000],         // fmove.l d0 to no register
        &[0xF200, 0x9800],         // fmovem.l d0 to two registers
        &[0xF210, 0xE001],         // fmovem.x, reversed list without -(An)
        &[0xF240, 0x0020],         // fscc, condition above 31
        &[0xF2A0, 0x0000],         // fbcc, condition above 31
        &[0xF010, 0x8100],         // ptestw at level 0 with a register
        &[0xF010, 0x4C01],         // pmove crp with a reserved bit
        &[0xF620, 0x1000],         // move16 without bit 15
        &[0xF800, 0x0000, 0x2000], // lpstop
    ];
    for words in cases {
        for cpu in CpuVariant::ALL {
            assert_eq!(text(words, cpu), None, "{words:04X?} on {cpu}");
        }
    }
}
