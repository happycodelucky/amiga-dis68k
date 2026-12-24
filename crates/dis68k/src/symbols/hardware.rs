//! Names for fixed addresses and for the fields of system structures.

/// The custom chips. `$DFF000` is also BLTDDAT, but programs load it as the
/// base of the others.
const CUSTOM: u32 = 0x00DF_F000;
const CIA_A: u32 = 0x00BF_E001;
const CIA_B: u32 = 0x00BF_D000;

/// Offsets from `CUSTOM`, as named in the Amiga Hardware Reference Manual.
static CUSTOM_REGISTERS: &[(u32, &str)] = &[
    (0x002, "DMACONR"),
    (0x004, "VPOSR"),
    (0x006, "VHPOSR"),
    (0x008, "DSKDATR"),
    (0x00A, "JOY0DAT"),
    (0x00C, "JOY1DAT"),
    (0x00E, "CLXDAT"),
    (0x010, "ADKCONR"),
    (0x012, "POT0DAT"),
    (0x014, "POT1DAT"),
    (0x016, "POTGOR"),
    (0x018, "SERDATR"),
    (0x01A, "DSKBYTR"),
    (0x01C, "INTENAR"),
    (0x01E, "INTREQR"),
    (0x020, "DSKPTH"),
    (0x022, "DSKPTL"),
    (0x024, "DSKLEN"),
    (0x026, "DSKDAT"),
    (0x028, "REFPTR"),
    (0x02A, "VPOSW"),
    (0x02C, "VHPOSW"),
    (0x02E, "COPCON"),
    (0x030, "SERDAT"),
    (0x032, "SERPER"),
    (0x034, "POTGO"),
    (0x036, "JOYTEST"),
    (0x038, "STREQU"),
    (0x03A, "STRVBL"),
    (0x03C, "STRHOR"),
    (0x03E, "STRLONG"),
    (0x040, "BLTCON0"),
    (0x042, "BLTCON1"),
    (0x044, "BLTAFWM"),
    (0x046, "BLTALWM"),
    (0x048, "BLTCPTH"),
    (0x04A, "BLTCPTL"),
    (0x04C, "BLTBPTH"),
    (0x04E, "BLTBPTL"),
    (0x050, "BLTAPTH"),
    (0x052, "BLTAPTL"),
    (0x054, "BLTDPTH"),
    (0x056, "BLTDPTL"),
    (0x058, "BLTSIZE"),
    (0x05A, "BLTCON0L"),
    (0x05C, "BLTSIZV"),
    (0x05E, "BLTSIZH"),
    (0x060, "BLTCMOD"),
    (0x062, "BLTBMOD"),
    (0x064, "BLTAMOD"),
    (0x066, "BLTDMOD"),
    (0x070, "BLTCDAT"),
    (0x072, "BLTBDAT"),
    (0x074, "BLTADAT"),
    (0x07C, "DENISEID"),
    (0x07E, "DSKSYNC"),
    (0x080, "COP1LCH"),
    (0x082, "COP1LCL"),
    (0x084, "COP2LCH"),
    (0x086, "COP2LCL"),
    (0x088, "COPJMP1"),
    (0x08A, "COPJMP2"),
    (0x08C, "COPINS"),
    (0x08E, "DIWSTRT"),
    (0x090, "DIWSTOP"),
    (0x092, "DDFSTRT"),
    (0x094, "DDFSTOP"),
    (0x096, "DMACON"),
    (0x098, "CLXCON"),
    (0x09A, "INTENA"),
    (0x09C, "INTREQ"),
    (0x09E, "ADKCON"),
    (0x0A0, "AUD0LCH"),
    (0x0A2, "AUD0LCL"),
    (0x0A4, "AUD0LEN"),
    (0x0A6, "AUD0PER"),
    (0x0A8, "AUD0VOL"),
    (0x0AA, "AUD0DAT"),
    (0x0B0, "AUD1LCH"),
    (0x0B2, "AUD1LCL"),
    (0x0B4, "AUD1LEN"),
    (0x0B6, "AUD1PER"),
    (0x0B8, "AUD1VOL"),
    (0x0BA, "AUD1DAT"),
    (0x0C0, "AUD2LCH"),
    (0x0C2, "AUD2LCL"),
    (0x0C4, "AUD2LEN"),
    (0x0C6, "AUD2PER"),
    (0x0C8, "AUD2VOL"),
    (0x0CA, "AUD2DAT"),
    (0x0D0, "AUD3LCH"),
    (0x0D2, "AUD3LCL"),
    (0x0D4, "AUD3LEN"),
    (0x0D6, "AUD3PER"),
    (0x0D8, "AUD3VOL"),
    (0x0DA, "AUD3DAT"),
    (0x0E0, "BPL1PTH"),
    (0x0E2, "BPL1PTL"),
    (0x0E4, "BPL2PTH"),
    (0x0E6, "BPL2PTL"),
    (0x0E8, "BPL3PTH"),
    (0x0EA, "BPL3PTL"),
    (0x0EC, "BPL4PTH"),
    (0x0EE, "BPL4PTL"),
    (0x0F0, "BPL5PTH"),
    (0x0F2, "BPL5PTL"),
    (0x0F4, "BPL6PTH"),
    (0x0F6, "BPL6PTL"),
    (0x0F8, "BPL7PTH"),
    (0x0FA, "BPL7PTL"),
    (0x0FC, "BPL8PTH"),
    (0x0FE, "BPL8PTL"),
    (0x100, "BPLCON0"),
    (0x102, "BPLCON1"),
    (0x104, "BPLCON2"),
    (0x106, "BPLCON3"),
    (0x108, "BPL1MOD"),
    (0x10A, "BPL2MOD"),
    (0x10C, "BPLCON4"),
    (0x10E, "CLXCON2"),
    (0x110, "BPL1DAT"),
    (0x112, "BPL2DAT"),
    (0x114, "BPL3DAT"),
    (0x116, "BPL4DAT"),
    (0x118, "BPL5DAT"),
    (0x11A, "BPL6DAT"),
    (0x11C, "BPL7DAT"),
    (0x11E, "BPL8DAT"),
    (0x120, "SPR0PTH"),
    (0x122, "SPR0PTL"),
    (0x124, "SPR1PTH"),
    (0x126, "SPR1PTL"),
    (0x128, "SPR2PTH"),
    (0x12A, "SPR2PTL"),
    (0x12C, "SPR3PTH"),
    (0x12E, "SPR3PTL"),
    (0x130, "SPR4PTH"),
    (0x132, "SPR4PTL"),
    (0x134, "SPR5PTH"),
    (0x136, "SPR5PTL"),
    (0x138, "SPR6PTH"),
    (0x13A, "SPR6PTL"),
    (0x13C, "SPR7PTH"),
    (0x13E, "SPR7PTL"),
    (0x140, "SPR0POS"),
    (0x142, "SPR0CTL"),
    (0x144, "SPR0DATA"),
    (0x146, "SPR0DATB"),
    (0x148, "SPR1POS"),
    (0x14A, "SPR1CTL"),
    (0x14C, "SPR1DATA"),
    (0x14E, "SPR1DATB"),
    (0x150, "SPR2POS"),
    (0x152, "SPR2CTL"),
    (0x154, "SPR2DATA"),
    (0x156, "SPR2DATB"),
    (0x158, "SPR3POS"),
    (0x15A, "SPR3CTL"),
    (0x15C, "SPR3DATA"),
    (0x15E, "SPR3DATB"),
    (0x160, "SPR4POS"),
    (0x162, "SPR4CTL"),
    (0x164, "SPR4DATA"),
    (0x166, "SPR4DATB"),
    (0x168, "SPR5POS"),
    (0x16A, "SPR5CTL"),
    (0x16C, "SPR5DATA"),
    (0x16E, "SPR5DATB"),
    (0x170, "SPR6POS"),
    (0x172, "SPR6CTL"),
    (0x174, "SPR6DATA"),
    (0x176, "SPR6DATB"),
    (0x178, "SPR7POS"),
    (0x17A, "SPR7CTL"),
    (0x17C, "SPR7DATA"),
    (0x17E, "SPR7DATB"),
    (0x180, "COLOR00"),
    (0x182, "COLOR01"),
    (0x184, "COLOR02"),
    (0x186, "COLOR03"),
    (0x188, "COLOR04"),
    (0x18A, "COLOR05"),
    (0x18C, "COLOR06"),
    (0x18E, "COLOR07"),
    (0x190, "COLOR08"),
    (0x192, "COLOR09"),
    (0x194, "COLOR10"),
    (0x196, "COLOR11"),
    (0x198, "COLOR12"),
    (0x19A, "COLOR13"),
    (0x19C, "COLOR14"),
    (0x19E, "COLOR15"),
    (0x1A0, "COLOR16"),
    (0x1A2, "COLOR17"),
    (0x1A4, "COLOR18"),
    (0x1A6, "COLOR19"),
    (0x1A8, "COLOR20"),
    (0x1AA, "COLOR21"),
    (0x1AC, "COLOR22"),
    (0x1AE, "COLOR23"),
    (0x1B0, "COLOR24"),
    (0x1B2, "COLOR25"),
    (0x1B4, "COLOR26"),
    (0x1B6, "COLOR27"),
    (0x1B8, "COLOR28"),
    (0x1BA, "COLOR29"),
    (0x1BC, "COLOR30"),
    (0x1BE, "COLOR31"),
    (0x1C0, "HTOTAL"),
    (0x1C2, "HSSTOP"),
    (0x1C4, "HBSTRT"),
    (0x1C6, "HBSTOP"),
    (0x1C8, "VTOTAL"),
    (0x1CA, "VSSTOP"),
    (0x1CC, "VBSTRT"),
    (0x1CE, "VBSTOP"),
    (0x1D0, "SPRHSTRT"),
    (0x1D2, "SPRHSTOP"),
    (0x1D4, "BPLHSTRT"),
    (0x1D6, "BPLHSTOP"),
    (0x1D8, "HHPOSW"),
    (0x1DA, "HHPOSR"),
    (0x1DC, "BEAMCON0"),
    (0x1DE, "HSSTRT"),
    (0x1E0, "VSSTRT"),
    (0x1E2, "HCENTER"),
    (0x1E4, "DIWHIGH"),
    (0x1FC, "FMODE"),
];

/// Each register is 256 bytes after the last.
static CIA_REGISTERS: [&str; 16] = [
    "PRA", "PRB", "DDRA", "DDRB", "TALO", "TAHI", "TBLO", "TBHI", "TODLOW", "TODMID", "TODHI", "",
    "SDR", "ICR", "CRA", "CRB",
];

/// Fields that every library base has: offset, length and name.
static LIBRARY_FIELDS: &[(i16, i16, &str)] = &[
    (14, 1, "lib_Flags"),
    (16, 2, "lib_NegSize"),
    (18, 2, "lib_PosSize"),
    (20, 2, "lib_Version"),
    (22, 2, "lib_Revision"),
    (24, 4, "lib_IdString"),
    (28, 4, "lib_Sum"),
    (32, 2, "lib_OpenCnt"),
];

/// Fields of ExecBase: offset, length and name.
static EXEC_FIELDS: &[(i16, i16, &str)] = &[
    (34, 2, "SoftVer"),
    (36, 2, "LowMemChkSum"),
    (38, 4, "ChkBase"),
    (42, 4, "ColdCapture"),
    (46, 4, "CoolCapture"),
    (50, 4, "WarmCapture"),
    (54, 4, "SysStkUpper"),
    (58, 4, "SysStkLower"),
    (62, 4, "MaxLocMem"),
    (66, 4, "DebugEntry"),
    (70, 4, "DebugData"),
    (74, 4, "AlertData"),
    (78, 4, "MaxExtMem"),
    (82, 2, "ChkSum"),
    (84, 192, "IntVects"),
    (276, 4, "ThisTask"),
    (280, 4, "IdleCount"),
    (284, 4, "DispCount"),
    (288, 2, "Quantum"),
    (290, 2, "Elapsed"),
    (292, 2, "SysFlags"),
    (294, 1, "IDNestCnt"),
    (295, 1, "TDNestCnt"),
    (296, 2, "AttnFlags"),
    (298, 2, "AttnResched"),
    (300, 4, "ResModules"),
    (304, 4, "TaskTrapCode"),
    (308, 4, "TaskExceptCode"),
    (312, 4, "TaskExitCode"),
    (316, 4, "TaskSigAlloc"),
    (320, 2, "TaskTrapAlloc"),
    (322, 14, "MemList"),
    (336, 14, "ResourceList"),
    (350, 14, "DeviceList"),
    (364, 14, "IntrList"),
    (378, 14, "LibList"),
    (392, 14, "PortList"),
    (406, 14, "TaskReady"),
    (420, 14, "TaskWait"),
    (434, 80, "SoftInts"),
    (514, 16, "LastAlert"),
    (530, 1, "VBlankFrequency"),
    (531, 1, "PowerSupplyFrequency"),
    (532, 14, "SemaphoreList"),
    (546, 4, "KickMemPtr"),
    (550, 4, "KickTagPtr"),
    (554, 4, "KickCheckSum"),
    (560, 4, "ex_LaunchPoint"),
    (564, 4, "ex_RamLibPrivate"),
    (568, 4, "ex_EClockFrequency"),
    (572, 4, "ex_CacheControl"),
    (576, 4, "ex_TaskID"),
    (600, 4, "ex_MMULock"),
    (616, 12, "ex_MemHandlers"),
    (628, 4, "ex_MemHandler"),
];

/// Name a hardware register.
pub(crate) fn register_name(address: u32) -> Option<String> {
    if address == CUSTOM {
        return Some("custom chips".to_string());
    }
    if let Some(offset) = address.checked_sub(CUSTOM) {
        let at = CUSTOM_REGISTERS.binary_search_by_key(&(offset & !1), |entry| entry.0);
        let (_, name) = CUSTOM_REGISTERS[at.ok()?];
        return Some(if offset & 1 == 0 {
            name.to_string()
        } else {
            format!("{name}+1")
        });
    }
    let cia = |base: u32, chip: char| {
        let offset = address.checked_sub(base)?;
        let name = *CIA_REGISTERS.get(offset as usize / 0x100)?;
        (offset % 0x100 == 0 && !name.is_empty()).then(|| format!("CIA{chip}{name}"))
    };
    cia(CIA_A, 'A').or_else(|| cia(CIA_B, 'B'))
}

/// Name a field of a library base.
pub(crate) fn library_field(library: &str, offset: i16) -> Option<String> {
    let own: &[_] = if library == "exec" { EXEC_FIELDS } else { &[] };
    let (start, _, name) = LIBRARY_FIELDS
        .iter()
        .chain(own)
        .find(|&&(start, length, _)| (start..start + length).contains(&offset))?;
    Some(match offset - start {
        0 => name.to_string(),
        inside => format!("{name}+{inside}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_registers() {
        let name = |address| register_name(address).unwrap_or_default();
        assert_eq!(name(0xDFF000), "custom chips");
        assert_eq!(name(0xDFF09A), "INTENA");
        assert_eq!(name(0xDFF006), "VHPOSR");
        assert_eq!(name(0xDFF007), "VHPOSR+1");
        assert_eq!(name(0xDFF180), "COLOR00");
        assert_eq!(name(0xDFF0E0), "BPL1PTH");
        assert_eq!(name(0xDFF0D8), "AUD3VOL");
        assert_eq!(name(0xBFE001), "CIAAPRA");
        assert_eq!(name(0xBFEC01), "CIAASDR");
        assert_eq!(name(0xBFD100), "CIABPRB");
        for unnamed in [
            0, 4, 0xDFF068, 0xDFF1FE, 0xDFF200, 0xBFE000, 0xBFD001, 0xBFEB01,
        ] {
            assert_eq!(register_name(unnamed), None, "{unnamed:06X}");
        }
        assert!(CUSTOM_REGISTERS.is_sorted_by_key(|entry| entry.0));
    }

    #[test]
    fn library_fields() {
        let field = |library, offset| library_field(library, offset).unwrap_or_default();
        assert_eq!(field("exec", 276), "ThisTask");
        assert_eq!(field("exec", 297), "AttnFlags+1");
        assert_eq!(field("exec", 530), "VBlankFrequency");
        assert_eq!(field("exec", 20), "lib_Version");
        assert_eq!(field("dos", 20), "lib_Version");
        assert_eq!(field("dos", 276), "");
    }
}
