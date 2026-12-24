//! Finds the instructions in a program by following its control flow.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::hunk::types::{HunkFile, HunkType};
use crate::m68k::addressing::{EffectiveAddress, IndexRegister};
use crate::m68k::decode::decode_instruction;
use crate::m68k::instruction::{Condition, Instruction, Mnemonic, Operand, Size};
use crate::m68k::registers::{register_bit, written_registers};
use crate::m68k::variants::CpuVariant;
use crate::output::formatter::OperandPart;
use crate::symbols::references::{
    operand_reference, read_pointer, HunkAddress, Reference, Relocations,
};

use super::strings::StringFinder;

/// How many instructions before an indexed jump may set it up.
const DISPATCH_SETUP: usize = 8;

/// The code found in a program.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pub instructions: BTreeMap<HunkAddress, Instruction>,
    /// Words in jump tables, by address.
    pub offsets: BTreeMap<HunkAddress, JumpOffset>,
    /// Where functions start, and the instructions that call each of them. The
    /// program's entry and code that only a pointer refers to have no callers.
    pub functions: BTreeMap<HunkAddress, BTreeSet<HunkAddress>>,
    /// Where the system or the caller starts the program.
    pub entries: BTreeSet<HunkAddress>,
    /// Locations whose address the program takes, so that code which cannot be
    /// followed may call them.
    pub pointers: BTreeSet<HunkAddress>,
    /// Instructions that follow one which something jumps into the middle of.
    pub rejoined: BTreeSet<HunkAddress>,
    /// Where indexed jumps can go.
    pub dispatches: BTreeMap<HunkAddress, BTreeSet<HunkAddress>>,
}

/// A word that holds the distance from a base address to a jump target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JumpOffset {
    pub base: HunkAddress,
    pub target: HunkAddress,
}

/// What happens after an instruction.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Exits {
    /// Execution can continue with the next instruction.
    pub next: bool,
    /// The operand that says where else it can go.
    pub target: Option<usize>,
    /// The target returns to the next instruction.
    pub call: bool,
}

pub(crate) fn exits(inst: &Instruction) -> Exits {
    let (next, jumps, call) = match inst.mnemonic {
        Mnemonic::Rts
        | Mnemonic::Rte
        | Mnemonic::Rtr
        | Mnemonic::Rtd
        | Mnemonic::Rtm
        | Mnemonic::Illegal
        | Mnemonic::Dc
        | Mnemonic::TrapA => (false, false, false),
        Mnemonic::Bra | Mnemonic::Jmp => (false, true, false),
        Mnemonic::Bcc | Mnemonic::Dbcc => (true, true, false),
        Mnemonic::Bsr | Mnemonic::Jsr => (true, true, true),
        _ => (true, false, false),
    };
    Exits {
        next,
        // The target is always the last operand
        target: inst.operands.len().checked_sub(1).filter(|_| jumps),
        call,
    }
}

/// Follow the program from its first instruction and from `entries`.
///
/// Branches and calls are certain to lead to code. A pointer may lead to code
/// or data, so its target counts as code only if everything reached from there
/// decodes.
pub(crate) fn trace(
    file: &HunkFile,
    relocations: &[Relocations],
    cpu: CpuVariant,
    entries: &[HunkAddress],
) -> Flow {
    let positions = file.hunks.iter().enumerate();
    let mut tracer = Tracer {
        file,
        relocations,
        cpu,
        positions: positions.map(|(at, hunk)| (hunk.index, at)).collect(),
        flow: Flow::default(),
        certain: Vec::new(),
        dispatches: Vec::new(),
        pointers: VecDeque::new(),
        ends: BTreeSet::new(),
        data: BTreeSet::new(),
        rejected: BTreeSet::new(),
        strings: file
            .hunks
            .iter()
            .map(|h| StringFinder::new(&h.data))
            .collect(),
        attempts_left: file.hunks.iter().map(|h| h.data.len()).sum::<usize>() * 8,
    };
    tracer.run(entries);
    let Flow {
        instructions,
        functions,
        ..
    } = &mut tracer.flow;
    functions.retain(|start, _| instructions.contains_key(start));
    tracer.flow
}

struct Tracer<'a> {
    file: &'a HunkFile,
    relocations: &'a [Relocations],
    cpu: CpuVariant,
    /// Position in the file of each hunk number.
    positions: BTreeMap<usize, usize>,
    flow: Flow,
    /// Locations that must be code.
    certain: Vec<HunkAddress>,
    /// Indexed jumps whose targets have not been looked for.
    dispatches: Vec<HunkAddress>,
    /// Locations that may be code.
    pointers: VecDeque<HunkAddress>,
    /// Locations after code that does not continue.
    ends: BTreeSet<HunkAddress>,
    /// Locations that instructions read or write.
    data: BTreeSet<HunkAddress>,
    /// Locations that lead to something other than code.
    rejected: BTreeSet<HunkAddress>,
    strings: Vec<StringFinder<'a>>,
    /// Instructions that failed attempts may still decode, so that a crafted
    /// file cannot make the search take very long.
    attempts_left: usize,
}

/// What is at a location that execution may reach.
enum Found {
    Instruction(Instruction),
    /// Already known to be an instruction.
    Known,
    /// Not an instruction, or one that overlaps something already found.
    Nothing,
}

type Instructions = BTreeMap<HunkAddress, Instruction>;

impl Tracer<'_> {
    fn run(&mut self, entries: &[HunkAddress]) {
        let first = self.file.hunks.first();
        let first = first.filter(|hunk| hunk.hunk_type == HunkType::Code);
        let start = first.map(|hunk| HunkAddress {
            hunk: hunk.index,
            offset: 0,
        });
        for &entry in start.iter().chain(entries) {
            self.flow.functions.entry(entry).or_default();
            self.flow.entries.insert(entry);
            self.certain.push(entry);
        }
        self.follow_certain();

        // Everything that instructions point to comes first, because it is
        // the best evidence of what is data
        self.follow_pointers();
        let mut others = Vec::new();
        for (hunk, relocations) in self.file.hunks.iter().zip(self.relocations) {
            let at = |offset| HunkAddress {
                hunk: hunk.index,
                offset,
            };
            others.extend(hunk.symbols.iter().map(|symbol| at(symbol.value)));
            others.push(at(0));
            // Those inside instructions have been followed
            let sites = relocations
                .offsets_from(0)
                .filter(|&site| covering(&self.flow.instructions, at(site)).is_none());
            let targets: Vec<_> = sites
                .filter_map(|site| self.location(read_pointer(&hunk.data, site, relocations)?))
                .collect();
            self.flow.pointers.extend(&targets);
            others.extend(targets);
        }
        self.pointers.extend(others);
        self.follow_pointers();

        // Code that nothing refers to, such as an unused function, usually
        // comes straight after other code
        while let Some(at) = self.ends.pop_first() {
            if let Some(nop) = self.final_nop(at) {
                self.accept(at, nop);
            } else {
                self.pointers.push_back(at);
            }
            self.follow_pointers();
        }
    }

    /// A `nop` that fills the last longword of a hunk.
    fn final_nop(&self, at: HunkAddress) -> Option<Instruction> {
        let hunk = &self.file.hunks[*self.positions.get(&at.hunk)?];
        match self.look_at(at, &BTreeMap::new()) {
            Found::Instruction(inst)
                if inst.mnemonic == Mnemonic::Nop
                    && after(at, &inst).offset as usize == hunk.data.len() =>
            {
                Some(inst)
            }
            _ => None,
        }
    }

    fn follow_certain(&mut self) {
        loop {
            if let Some(at) = self.certain.pop() {
                // Overlapping instructions cannot both be printed, so the
                // first one found stays
                match self.look_at(at, &BTreeMap::new()) {
                    Found::Instruction(inst) => self.accept(at, inst),
                    Found::Known => {}
                    Found::Nothing => {
                        if let Some(start) = covering(&self.flow.instructions, at) {
                            let inst = &self.flow.instructions[&start];
                            self.flow.rejoined.insert(after(start, inst));
                        }
                    }
                }
            } else if let Some(at) = self.dispatches.pop() {
                self.follow_dispatch(at);
            } else {
                return;
            }
        }
    }

    fn follow_pointers(&mut self) {
        while let Some(at) = self.pointers.pop_front() {
            if self.flow.instructions.contains_key(&at) {
                if self.flow.pointers.contains(&at) {
                    self.flow.functions.entry(at).or_default();
                }
                continue;
            }
            if !self.may_be_code(at) {
                continue;
            }
            let Some(found) = self.attempt(at) else {
                continue;
            };
            self.flow.functions.entry(at).or_default();
            for (at, inst) in found {
                self.accept(at, inst);
            }
            self.follow_certain();
        }
    }

    /// Whether to try a location that something points to.
    fn may_be_code(&mut self, at: HunkAddress) -> bool {
        let Some(&position) = self.positions.get(&at.hunk) else {
            return false;
        };
        let hunk = &self.file.hunks[position];
        hunk.hunk_type == HunkType::Code
            && !self.data.contains(&at)
            && (at.offset as usize) < hunk.data.len()
            && self.strings[position].find(at.offset as usize).is_none()
            && !self.is_text_before_function(at, &hunk.data)
    }

    /// Whether a few characters and one or two zeros fill the space up to a
    /// function. `"."` for instance also means `move.l d0,d7`.
    fn is_text_before_function(&self, at: HunkAddress, data: &[u8]) -> bool {
        let rest = &data[at.offset as usize..];
        let text = rest.iter().take(8).take_while(|b| b.is_ascii_graphic());
        let length = text.count();
        length > 0
            && (1..=2).any(|zeros| {
                let end = length + zeros;
                rest.get(length..end)
                    .is_some_and(|r| r.iter().all(|&b| b == 0))
                    && moved(at, end as i64)
                        .is_some_and(|next| self.flow.functions.contains_key(&next))
            })
    }

    /// Find all the code reached from a location, or `None` if any of it
    /// cannot be code.
    fn attempt(&mut self, start: HunkAddress) -> Option<Instructions> {
        let mut found = BTreeMap::new();
        // Each location, and the one it was reached from
        let mut reached = vec![(start, None)];
        let mut from: BTreeMap<HunkAddress, Option<HunkAddress>> = BTreeMap::new();

        while let Some((at, source)) = reached.pop() {
            if from.contains_key(&at) {
                continue;
            }
            from.insert(at, source);
            self.attempts_left = self.attempts_left.checked_sub(1)?;

            let look = if self.rejected.contains(&at) {
                Found::Nothing
            } else {
                self.look_at(at, &found)
            };
            let inst = match look {
                Found::Known => continue,
                // Real code has no use for these
                Found::Instruction(inst)
                    if !matches!(inst.mnemonic, Mnemonic::Illegal | Mnemonic::TrapA) =>
                {
                    inst
                }
                _ => {
                    // Whatever led here is not code either
                    let mut failed = Some(at);
                    while let Some(at) = failed {
                        self.rejected.insert(at);
                        failed = from[&at];
                    }
                    return None;
                }
            };
            let (next, target) = self.successors(at, &inst);
            // The next instruction is tried first
            reached.extend(target.map(|target| (target, Some(at))));
            reached.extend(next.map(|next| (next, Some(at))));
            found.insert(at, inst);
        }
        Some(found)
    }

    /// Add an instruction, and queue everything it leads or points to.
    fn accept(&mut self, at: HunkAddress, inst: Instruction) {
        let (next, target) = self.successors(at, &inst);
        let exits = exits(&inst);
        if let (true, Some(target)) = (exits.call, target) {
            self.flow.functions.entry(target).or_default().insert(at);
        }
        if exits.target.is_some() && target.is_none() {
            self.dispatches.push(at);
        }
        self.certain.extend(target);
        self.certain.extend(next);
        if !exits.next {
            self.ends.insert(after(at, &inst));
        }

        for index in (0..inst.operands.len()).filter(|&i| Some(i) != exits.target) {
            for part in OperandPart::ALL {
                let Some(location) = self.operand_location(at, &inst, index, part) else {
                    continue;
                };
                let takes_address = matches!(inst.mnemonic, Mnemonic::Lea | Mnemonic::Pea)
                    || matches!(
                        inst.operands[index],
                        Operand::Ea(EffectiveAddress::Immediate(_))
                    );
                if takes_address {
                    self.flow.pointers.insert(location);
                    self.pointers.push_back(location);
                } else {
                    self.data.insert(location);
                }
            }
        }
        self.flow.instructions.insert(at, inst);
    }

    /// The instruction after this one and the one it jumps to, where known.
    fn successors(
        &self,
        at: HunkAddress,
        inst: &Instruction,
    ) -> (Option<HunkAddress>, Option<HunkAddress>) {
        let exits = exits(inst);
        let next = exits.next.then(|| after(at, inst));
        let target = exits
            .target
            .filter(|&index| is_direct(&inst.operands[index]))
            .and_then(|index| self.operand_location(at, inst, index, OperandPart::Main));
        (next, target)
    }

    fn operand_location(
        &self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
        part: OperandPart,
    ) -> Option<HunkAddress> {
        let relocations = &self.relocations[*self.positions.get(&at.hunk)?];
        self.location(operand_reference(inst, index, part, at.hunk, relocations)?)
    }

    /// The location of a reference, if it is inside its hunk.
    fn location(&self, reference: Reference) -> Option<HunkAddress> {
        let hunk = &self.file.hunks[*self.positions.get(&reference.hunk)?];
        let offset = u32::try_from(reference.offset).ok()?;
        (offset < hunk.alloc_size.max(hunk.data.len() as u32)).then_some(HunkAddress {
            hunk: reference.hunk,
            offset,
        })
    }

    /// Decode the instruction at a location. `extra` holds instructions that
    /// are not part of the program yet.
    fn look_at(&self, at: HunkAddress, extra: &Instructions) -> Found {
        if self.flow.instructions.contains_key(&at) {
            return Found::Known;
        }
        let Some(&position) = self.positions.get(&at.hunk) else {
            return Found::Nothing;
        };
        let data = &self.file.hunks[position].data;
        let relocations = &self.relocations[position];
        // Instructions are at even addresses, and opcodes are not relocated
        if !at.offset.is_multiple_of(2) || relocations.overlap(at.offset, 2) {
            return Found::Nothing;
        }
        let Ok(inst) = decode_instruction(data, at.offset as usize, 0, self.cpu) else {
            return Found::Nothing;
        };
        // `ori.b #0,d0` does nothing, but it is what zeros decode to
        let is_code = inst.mnemonic != Mnemonic::Dc && inst.raw_bytes != [0; 4];
        if !is_code || !relocations.fit(&inst) {
            return Found::Nothing;
        }
        let end = after(at, &inst);
        let overlaps = |found: &Instructions| {
            covering(found, at).is_some() || found.range(at..end).next().is_some()
        };
        if overlaps(&self.flow.instructions)
            || overlaps(extra)
            || self.flow.offsets.range(at..end).next().is_some()
        {
            return Found::Nothing;
        }
        Found::Instruction(inst)
    }

    /// Find where a jump that depends on a register can go.
    fn follow_dispatch(&mut self, at: HunkAddress) {
        let targets = match self.offset_table(at) {
            Some((table, base)) => self.read_offsets(at, table, base),
            None => self.branch_table(at),
        };
        if exits(&self.flow.instructions[&at]).call {
            for &target in &targets {
                self.flow.functions.entry(target).or_default().insert(at);
            }
        }
        if !targets.is_empty() {
            self.certain.extend(&targets);
            self.flow.dispatches.insert(at, targets);
        }
    }

    /// The instructions that run straight into the one at `at`, last first.
    fn before(&self, at: HunkAddress) -> impl Iterator<Item = (HunkAddress, &Instruction)> {
        let mut end = at;
        let previous = self.flow.instructions.range(..at).rev();
        previous
            .take_while(move |(&start, inst)| {
                let joined = start.hunk == end.hunk && after(start, inst) == end;
                end = start;
                joined && exits(inst).next
            })
            .take(DISPATCH_SETUP)
            .map(|(&start, inst)| (start, inst))
    }

    /// The address that a register holds before the instruction at `at`, if it
    /// has just been loaded.
    fn address_before(&self, at: HunkAddress, register: u8) -> Option<HunkAddress> {
        let bit = register_bit(IndexRegister::Address(register));
        let (load_at, load) = self
            .before(at)
            .find(|(_, inst)| written_registers(inst) & bit != 0)?;
        let loads = match load.mnemonic {
            Mnemonic::Lea => is_direct(&load.operands[0]),
            Mnemonic::Movea => matches!(
                load.operands[0],
                Operand::Ea(EffectiveAddress::Immediate(_))
            ),
            _ => false,
        };
        self.operand_location(load_at, load, 0, OperandPart::Main)
            .filter(|_| loads)
    }

    /// Recognise a jump through a table of word offsets, and return the table
    /// and the address that the offsets are relative to.
    ///
    /// Compilers and people write these forms, among others:
    ///
    /// ```text
    /// move.w table(pc,d0.w),d0    lea    table(pc),a0    lea    table(pc),a0
    /// jmp    base(pc,d0.w)        move.w (a0,d0.w),d0    adda.w (a0,d0.w),a0
    ///                             jmp    (a0,d0.w)       jmp    (a0)
    /// ```
    fn offset_table(&self, at: HunkAddress) -> Option<(HunkAddress, HunkAddress)> {
        let jump = &self.flow.instructions[&at];
        let Operand::Ea(target) = jump.operands.last()? else {
            return None;
        };
        // The register that the offset is loaded into
        let register = match *target {
            EffectiveAddress::PcIndex { index_reg, .. }
            | EffectiveAddress::AddressIndex { index_reg, .. } => index_reg,
            EffectiveAddress::AddressIndirect(reg) => IndexRegister::Address(reg),
            _ => return None,
        };
        let bit = register_bit(register);
        let (load_at, load) = self
            .before(at)
            .find(|(_, inst)| written_registers(inst) & bit != 0)?;
        let expected = match register {
            IndexRegister::Data(_) => Mnemonic::Move,
            IndexRegister::Address(_) => Mnemonic::Adda,
        };
        if load.mnemonic != expected || load.size != Some(Size::Word) {
            return None;
        }

        let table = self.indexed_address(load_at, load, 0)?;
        let base = match *target {
            EffectiveAddress::AddressIndirect(reg) => self.address_before(load_at, reg)?,
            _ => self.indexed_address(at, jump, jump.operands.len() - 1)?,
        };
        Some((table, base))
    }

    /// The address that an indexed operand adds its index register to.
    fn indexed_address(
        &self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
    ) -> Option<HunkAddress> {
        match inst.operands[index] {
            Operand::Ea(EffectiveAddress::PcIndex { .. }) => {
                self.operand_location(at, inst, index, OperandPart::Main)
            }
            Operand::Ea(EffectiveAddress::AddressIndex {
                reg, displacement, ..
            }) => moved(self.address_before(at, reg)?, displacement.into()),
            _ => None,
        }
    }

    /// Read a table of word offsets. It ends where the first target after it
    /// begins, or earlier if the program checks the index.
    fn read_offsets(
        &mut self,
        jump: HunkAddress,
        table: HunkAddress,
        base: HunkAddress,
    ) -> BTreeSet<HunkAddress> {
        let Some(&position) = self.positions.get(&table.hunk) else {
            return BTreeSet::new();
        };
        let data = &self.file.hunks[position].data;
        let count = self.index_limit(jump).unwrap_or(u32::MAX);

        let mut targets = BTreeSet::new();
        let mut end = None;
        for index in 0..count {
            let Some(word) = moved(table, 2 * i64::from(index)) else {
                break;
            };
            let at = word.offset as usize;
            let Some(&[high, low]) = data.get(at..at + 2) else {
                break;
            };
            let last = HunkAddress {
                offset: word.offset + 1,
                ..word
            };
            let taken = !word.offset.is_multiple_of(2)
                || end.is_some_and(|end| word >= end)
                || self.flow.offsets.contains_key(&word)
                || self.instruction_covering(last).is_some()
                || self.relocations[position].overlap(word.offset, 2);
            if taken {
                break;
            }
            let distance = i16::from_be_bytes([high, low]);
            let Some(target) = moved(base, distance.into()) else {
                break;
            };
            if let Found::Nothing = self.look_at(target, &BTreeMap::new()) {
                break;
            }
            self.flow.offsets.insert(word, JumpOffset { base, target });
            targets.insert(target);
            if target > word && end.is_none_or(|end| target < end) {
                end = Some(target);
            }
        }
        targets
    }

    /// How many values the index of a jump can have, if the program checks it
    /// just before: `cmpi.w #6,d0` then `bcc`.
    fn index_limit(&self, jump: HunkAddress) -> Option<u32> {
        let mut branch = None;
        for (_, inst) in self.before(jump) {
            if let (
                Mnemonic::Cmpi,
                Some(condition),
                [Operand::Ea(EffectiveAddress::Immediate(limit)), Operand::Ea(EffectiveAddress::DataDirect(_))],
            ) = (inst.mnemonic, branch, &inst.operands[..])
            {
                return match condition {
                    Condition::Cc | Condition::Ge => Some(*limit),
                    Condition::Hi | Condition::Gt => limit.checked_add(1),
                    _ => None,
                };
            }
            branch = inst.condition.filter(|_| inst.mnemonic == Mnemonic::Bcc);
        }
        None
    }

    /// Read a table of `bra` or `jmp` instructions that a jump goes into.
    fn branch_table(&mut self, jump: HunkAddress) -> BTreeSet<HunkAddress> {
        let inst = &self.flow.instructions[&jump];
        let index = inst.operands.len() - 1;
        let Some(start) = self.indexed_address(jump, inst, index) else {
            return BTreeSet::new();
        };
        let count = self.index_limit(jump).unwrap_or(u32::MAX);

        let mut entries = BTreeSet::new();
        let mut at = start;
        let mut end = None;
        while (entries.len() as u32) < count && end.is_none_or(|end| at < end) {
            let Found::Instruction(inst) = self.look_at(at, &BTreeMap::new()) else {
                break;
            };
            let (None, Some(target)) = self.successors(at, &inst) else {
                break;
            };
            entries.insert(at);
            if target > at && end.is_none_or(|end| target < end) {
                end = Some(target);
            }
            at = after(at, &inst);
        }
        if entries.is_empty() {
            // Perhaps a jump into a row of repeated instructions
            self.pointers.push_back(start);
        }
        entries
    }

    /// The instruction that contains a location, if one has been found.
    fn instruction_covering(&self, at: HunkAddress) -> Option<HunkAddress> {
        covering(&self.flow.instructions, at)
    }
}

fn covering(instructions: &Instructions, at: HunkAddress) -> Option<HunkAddress> {
    let (&start, inst) = instructions.range(..=at).next_back()?;
    (start.hunk == at.hunk && after(start, inst) > at).then_some(start)
}

/// Whether an operand names one location, whatever the registers hold.
pub(crate) fn is_direct(operand: &Operand) -> bool {
    match operand {
        Operand::Displacement8(_) | Operand::Displacement16(_) | Operand::Displacement32(_) => true,
        Operand::Ea(ea) => matches!(
            ea,
            EffectiveAddress::AbsoluteLong(_)
                | EffectiveAddress::PcDisplacement(_)
                | EffectiveAddress::PcBaseDisplacement {
                    index_reg: None,
                    ..
                }
        ),
        _ => false,
    }
}

/// The location after an instruction.
pub(crate) fn after(at: HunkAddress, inst: &Instruction) -> HunkAddress {
    HunkAddress {
        offset: at.offset + u32::from(inst.size_bytes),
        ..at
    }
}

fn moved(at: HunkAddress, distance: i64) -> Option<HunkAddress> {
    let offset = u32::try_from(i64::from(at.offset) + distance).ok()?;
    Some(HunkAddress { offset, ..at })
}
