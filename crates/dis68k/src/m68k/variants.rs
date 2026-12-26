/// CPU variant selection for instruction decoding.
///
/// An instruction that the variant does not have becomes a `dc.w` data
/// constant. Most instructions stayed once a CPU had added them, but not all:
/// see [`CpuSet`].
///
/// From the 68020 on, this includes the FPU. The 68020 can also have a 68851
/// MMU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CpuVariant {
    /// MC68000 — the original 16/32-bit processor.
    M68000,
    /// MC68010 — adds virtual memory support, MOVE from SR made privileged.
    M68010,
    /// MC68020 — full 32-bit, bit fields, 32-bit mul/div, enhanced addressing.
    M68020,
    /// MC68030 — on-chip MMU and data cache.
    M68030,
    /// MC68040 — integrated FPU, a different MMU, `MOVE16`.
    M68040,
    /// MC68060 — superscalar. Some older instructions are emulated by
    /// software, and count as present.
    M68060,
}

impl std::fmt::Display for CpuVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CpuVariant::M68000 => f.write_str("68000"),
            CpuVariant::M68010 => f.write_str("68010"),
            CpuVariant::M68020 => f.write_str("68020"),
            CpuVariant::M68030 => f.write_str("68030"),
            CpuVariant::M68040 => f.write_str("68040"),
            CpuVariant::M68060 => f.write_str("68060"),
        }
    }
}

impl CpuVariant {
    /// Every variant, oldest first.
    pub const ALL: [CpuVariant; 6] = [
        CpuVariant::M68000,
        CpuVariant::M68010,
        CpuVariant::M68020,
        CpuVariant::M68030,
        CpuVariant::M68040,
        CpuVariant::M68060,
    ];

    /// Parse a variant from a string like "68000" or "68020".
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "68000" | "m68000" | "M68000" => Some(CpuVariant::M68000),
            "68010" | "m68010" | "M68010" => Some(CpuVariant::M68010),
            "68020" | "m68020" | "M68020" => Some(CpuVariant::M68020),
            "68030" | "m68030" | "M68030" => Some(CpuVariant::M68030),
            "68040" | "m68040" | "M68040" => Some(CpuVariant::M68040),
            "68060" | "m68060" | "M68060" => Some(CpuVariant::M68060),
            _ => None,
        }
    }
}

/// The CPUs that have an instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CpuSet(u8);

impl CpuSet {
    const EMPTY: CpuSet = CpuSet(0);

    /// Only this CPU.
    pub(crate) const fn only(cpu: CpuVariant) -> Self {
        CpuSet(1 << cpu as u8)
    }

    /// From the first CPU to the last, including both.
    pub(crate) const fn range(first: CpuVariant, last: CpuVariant) -> Self {
        CpuSet((2 << last as u8) - (1 << first as u8))
    }

    pub(crate) fn and(self, other: Self) -> Self {
        CpuSet(self.0 & other.0)
    }

    pub(crate) fn or(self, other: Self) -> Self {
        CpuSet(self.0 | other.0)
    }

    /// The set itself, or nothing.
    pub(crate) fn when(self, condition: bool) -> Self {
        if condition {
            self
        } else {
            Self::EMPTY
        }
    }

    pub fn contains(self, cpu: CpuVariant) -> bool {
        self.0 & (1 << cpu as u8) != 0
    }

    /// The CPUs in the set, oldest first.
    pub fn iter(self) -> impl Iterator<Item = CpuVariant> {
        CpuVariant::ALL
            .into_iter()
            .filter(move |&cpu| self.contains(cpu))
    }

    /// The oldest CPU in the set.
    pub fn first(self) -> Option<CpuVariant> {
        self.iter().next()
    }
}

/// This CPU and every later one.
impl From<CpuVariant> for CpuSet {
    fn from(cpu: CpuVariant) -> Self {
        CpuSet::range(cpu, CpuVariant::M68060)
    }
}

impl std::fmt::Debug for CpuSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}
