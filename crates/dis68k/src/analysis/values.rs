//! Works out what registers hold, to tell which library a call goes to and
//! which hardware register an operand means.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Range;

use crate::hunk::types::HunkFile;
use crate::m68k::addressing::EffectiveAddress;
use crate::m68k::instruction::{Instruction, Mnemonic, Operand, Size};
use crate::m68k::registers::{result_registers, written_operand};
use crate::output::formatter::OperandPart;
use crate::symbols::amiga::{library_of_variable, lookup_offset};
use crate::symbols::references::{
    operand_reference, operand_target, read_long, read_pointer, HunkAddress, Reference,
    Relocations, Target,
};

use super::flow::{after, exits, is_direct, Flow};

const A4: usize = 12;
const A6: usize = 14;
const SP: usize = 15;
/// D0, D1, A0 and A1: the registers a called function may change.
const SCRATCH: [usize; 4] = [0, 1, 8, 9];

/// How often to repeat the analysis with better knowledge of memory. A base
/// that is copied from one variable to another takes one more round.
const ROUNDS: usize = 4;
/// The most stack entries to follow.
const STACK_LIMIT: usize = 128;

/// Vectors of exec.library.
const OPEN_LIBRARY: i32 = -552;
const OLD_OPEN_LIBRARY: i32 = -408;
const OPEN_RESOURCE: i32 = -498;
const OPEN_DEVICE: i32 = -444;
/// Where OpenDevice stores the device's base in an I/O request (`io_Device`).
const IO_DEVICE: i64 = 20;

/// Something about an instruction that its text does not show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Note {
    /// A call through a library base.
    Call { library: String, offset: i16 },
    /// An operand at a fixed address, such as a hardware register.
    Fixed(u32),
    /// A field of a library base.
    Field { library: String, offset: i16 },
}

/// What a register or a longword in memory holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Unknown,
    /// Whatever this register held when the current function was called.
    Entry(usize),
    /// A distance from the stack pointer when the function was called.
    Stack(i64),
    Number(u32),
    Address(HunkAddress),
    /// The base of a library, device or resource: an index into its names.
    Base(usize),
}

impl Value {
    fn join(self, other: Value) -> Value {
        if self == other {
            self
        } else {
            Value::Unknown
        }
    }

    fn plus(self, distance: i64) -> Value {
        match self {
            _ if distance == 0 => self,
            Value::Stack(offset) => Value::Stack(offset + distance),
            Value::Number(number) => Value::Number(number.wrapping_add(distance as u32)),
            Value::Address(at) => match u32::try_from(i64::from(at.offset) + distance) {
                Ok(offset) => Value::Address(HunkAddress { offset, ..at }),
                Err(_) => Value::Unknown,
            },
            _ => Value::Unknown,
        }
    }
}

/// Where an operand is in memory.
#[derive(Debug, Clone, Copy)]
enum Place {
    Unknown,
    Stack(i64),
    Hunk(HunkAddress),
    Fixed(u32),
    Base(usize, i64),
}

/// What is known at one point in a function.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    /// D0-D7, then A0-A7.
    registers: [Value; 16],
    /// Longwords on the stack.
    stack: BTreeMap<i64, Value>,
}

impl State {
    fn at_entry(registers: [Value; 16]) -> Self {
        let mut state = State {
            registers,
            stack: BTreeMap::new(),
        };
        state.registers[SP] = Value::Stack(0);
        state
    }

    fn unknown() -> Self {
        State::at_entry([Value::Unknown; 16])
    }

    /// Keep only what both states agree on. Returns whether this changed.
    fn join(&mut self, other: &State) -> bool {
        let mut changed = false;
        for (mine, &theirs) in self.registers.iter_mut().zip(&other.registers) {
            let joined = mine.join(theirs);
            changed |= *mine != joined;
            *mine = joined;
        }
        let before = self.stack.len();
        self.stack
            .retain(|at, value| other.stack.get(at) == Some(value));
        changed || self.stack.len() != before
    }

    fn store(&mut self, at: i64, size: i64, value: Value) {
        let near: Vec<i64> = self
            .stack
            .range(at - 3..at + size)
            .map(|(&k, _)| k)
            .collect();
        for key in near {
            self.stack.remove(&key);
        }
        if size == 4 && value != Value::Unknown && self.stack.len() < STACK_LIMIT {
            self.stack.insert(at, value);
        }
    }

    fn push(&mut self, value: Value) {
        self.registers[SP] = self.registers[SP].plus(-4);
        if let Value::Stack(at) = self.registers[SP] {
            self.store(at, 4, value);
        }
    }

    fn pop(&mut self) -> Value {
        let value = match self.registers[SP] {
            Value::Stack(at) => self.stack.get(&at).copied(),
            _ => None,
        };
        self.registers[SP] = self.registers[SP].plus(4);
        value.unwrap_or(Value::Unknown)
    }

    /// The effect of calling a function that follows the usual rules.
    fn call_library(&mut self) {
        self.drop_unused_stack();
        for register in SCRATCH {
            self.registers[register] = Value::Unknown;
        }
    }

    /// The effect of calling code that cannot be followed. Not every program
    /// treats A6 as a register to preserve.
    fn call_unknown(&mut self) {
        self.call_library();
        self.registers[A6] = Value::Unknown;
    }

    /// The effect of calling one of several functions.
    fn call_any(&mut self, functions: &[HunkAddress], returns: &Returns) {
        let before = self.clone();
        let mut after: Option<State> = None;
        for function in functions {
            let mut state = before.clone();
            match returns.get(function).copied().flatten() {
                Some(returned) => state.call(&returned),
                None => state.call_unknown(),
            }
            match &mut after {
                Some(after) => {
                    after.join(&state);
                }
                None => after = Some(state),
            }
        }
        *self = after.unwrap_or(before);
    }

    /// The state that a function called from here starts with.
    fn passed_on(&self) -> State {
        State::at_entry(self.registers.map(|value| match value {
            Value::Stack(_) => Value::Unknown,
            known => known,
        }))
    }

    /// The registers for the caller, when the function returns here.
    ///
    /// If the return address is not on top of the stack, this jumps to code
    /// that cannot be followed. A C program's `exit` does that: it goes back
    /// to where the program started.
    fn returned(&self) -> [Value; 16] {
        match self.registers[SP] {
            Value::Stack(offset) if offset >= 0 => self.registers,
            _ => {
                let mut state = State::at_entry(std::array::from_fn(Value::Entry));
                state.call_unknown();
                state.registers
            }
        }
    }

    /// Forget what is below the stack pointer. A called function uses it.
    fn drop_unused_stack(&mut self) {
        match self.registers[SP] {
            Value::Stack(top) => self.stack = self.stack.split_off(&top),
            _ => self.stack.clear(),
        }
    }

    /// The effect of calling a function, from the registers it returns with.
    fn call(&mut self, returned: &[Value; 16]) {
        self.drop_unused_stack();
        let before = self.registers;
        for (register, &value) in returned.iter().enumerate() {
            self.registers[register] = match value {
                Value::Entry(source) => before[source],
                Value::Stack(offset) if register == SP => before[SP].plus(offset),
                Value::Stack(_) => Value::Unknown,
                known => known,
            };
        }
    }
}

/// What the program stores in its own memory, wherever it does so.
#[derive(Debug, Default, PartialEq, Eq)]
struct Memory {
    longs: BTreeMap<HunkAddress, Value>,
    /// Bytes that something other than a whole longword was stored in.
    parts: BTreeSet<HunkAddress>,
}

impl Memory {
    fn store(&mut self, at: HunkAddress, size: Option<Size>, value: Value) {
        if size != Some(Size::Long) {
            self.parts.insert(at);
            return;
        }
        // Programs clear a variable before and after it holds a base, and a
        // call through zero means nothing
        let stored = self.longs.entry(at).or_insert(value);
        if *stored == Value::Number(0) {
            *stored = value;
        } else if value != Value::Number(0) {
            *stored = stored.join(value);
        }
    }

    /// Store something unknown in `length` bytes.
    fn clobber(&mut self, at: HunkAddress, length: u32) {
        // Enough marks for a search 3 bytes either way to find one
        let marks = (0..length).step_by(4);
        let offsets = marks.filter_map(|distance| at.offset.checked_add(distance));
        self.parts
            .extend(offsets.map(|offset| HunkAddress { offset, ..at }));
    }
}

/// The bytes that an instruction writes, counted from the address in its
/// operand. `None` if that is what its size says, and at most a longword.
fn wide_store(inst: &Instruction) -> Option<Range<i64>> {
    match (inst.mnemonic, inst.size) {
        // The list can be in a register
        (Mnemonic::Fmovem, _) => Some(0..fmovem_length(inst).unwrap_or(8 * 12)),
        // The length depends on what the coprocessor was doing. This is the
        // longest state frame, of a busy 68882
        (Mnemonic::Fsave | Mnemonic::Psave, _) => Some(0..216),
        // The CPU ignores the low four bits of the address
        (Mnemonic::Move16, _) => Some(-16..16),
        (_, Some(size)) if size.bytes() > 4 => Some(0..size.bytes().into()),
        _ => None,
    }
}

/// How many bytes FMOVEM copies. `None` if a register holds the list.
fn fmovem_length(inst: &Instruction) -> Option<i64> {
    inst.operands.iter().find_map(|operand| match operand {
        Operand::FloatRegisterList(list) => Some(12 * i64::from(list.count_ones())),
        Operand::FloatControl(registers) => Some(4 * i64::from(registers.count())),
        _ => None,
    })
}

/// The symbols of an object file, and whether other units can use them.
fn unit_symbols(file: &HunkFile) -> BTreeMap<HunkAddress, bool> {
    let mut symbols = BTreeMap::new();
    for hunk in file.hunks.iter().filter(|_| file.unit.is_some()) {
        for symbol in &hunk.symbols {
            let at = HunkAddress {
                hunk: hunk.index,
                offset: symbol.value,
            };
            *symbols.entry(at).or_default() |= symbol.exported;
        }
    }
    symbols
}

/// Describe the calls and operands that depend on what registers hold.
pub(crate) fn find_notes(
    file: &HunkFile,
    relocations: &[Relocations],
    flow: &Flow,
) -> BTreeMap<HunkAddress, Vec<Note>> {
    let positions = file.hunks.iter().enumerate();
    let mut program = Program {
        file,
        relocations,
        flow,
        positions: positions.map(|(at, hunk)| (hunk.index, at)).collect(),
        symbols: unit_symbols(file),
        joins: BTreeSet::new(),
        names: vec!["exec".to_string()],
        bases: BTreeMap::from([("exec".to_string(), 0)]),
        memory: None,
        globals: Value::Unknown,
        notes: BTreeMap::new(),
        steps_left: 0,
    };
    program.joins = program.find_joins();

    // Nothing is assumed about memory at first, so each round is right about
    // what it finds, and later rounds only find more
    for _ in 0..ROUNDS {
        let Some(returns) = program.find_returns() else {
            break;
        };
        let Some(states) = program.find_states(&returns) else {
            break;
        };
        let globals = program.find_globals(&states);
        let results = program.record(&states, &returns);
        program.notes = results.notes;
        if program.memory.as_ref() == Some(&results.stored) && program.globals == globals {
            break;
        }
        program.memory = Some(results.stored);
        program.globals = globals;
    }
    program.notes
}

/// The registers each function returns with, if it does return.
type Returns = BTreeMap<HunkAddress, Option<[Value; 16]>>;
type States = BTreeMap<HunkAddress, State>;

struct Program<'a> {
    file: &'a HunkFile,
    relocations: &'a [Relocations],
    flow: &'a Flow,
    /// Position in the file of each hunk number.
    positions: BTreeMap<usize, usize>,
    /// The symbols of an object file, and whether each is exported.
    symbols: BTreeMap<HunkAddress, bool>,
    /// Instructions that can be reached in more than one way.
    joins: BTreeSet<HunkAddress>,
    /// The names of libraries, devices and resources, and their indices.
    names: Vec<String>,
    bases: BTreeMap<String, usize>,
    /// What the previous round found, or `None` in the first.
    memory: Option<Memory>,
    /// What A4 holds throughout the program, if that is how it reaches its
    /// variables. Many compilers do this.
    globals: Value,
    notes: BTreeMap<HunkAddress, Vec<Note>>,
    /// Instructions that a search may still run, so that a crafted file cannot
    /// make it take very long.
    steps_left: usize,
}

/// What one round finds once it knows the state at every instruction.
#[derive(Default)]
struct Results {
    stored: Memory,
    notes: BTreeMap<HunkAddress, Vec<Note>>,
}

/// Where execution goes after an instruction.
enum Step {
    Next,
    /// On to these, and to the next instruction if `next` is set.
    Branch {
        next: bool,
        targets: Vec<HunkAddress>,
    },
    Call(Vec<HunkAddress>),
    Return,
    /// Nowhere that matters to a caller.
    Stop,
}

/// Functions that share code are treated as one.
#[derive(Default)]
struct Groups {
    parent: Vec<usize>,
    returns: Vec<Option<[Value; 16]>>,
    /// Where to continue once a function in the group is known to return.
    callers: Vec<BTreeSet<HunkAddress>>,
}

impl Groups {
    fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.returns.push(None);
        self.callers.push(BTreeSet::new());
        self.parent.len() - 1
    }

    fn find(&mut self, mut group: usize) -> usize {
        while self.parent[group] != group {
            self.parent[group] = self.parent[self.parent[group]];
            group = self.parent[group];
        }
        group
    }

    /// Add a way to return. Gives the callers that this affects.
    fn add_return(&mut self, group: usize, registers: &[Value; 16]) -> Vec<HunkAddress> {
        let group = self.find(group);
        let joined = match &self.returns[group] {
            Some(known) => std::array::from_fn(|i| known[i].join(registers[i])),
            None => *registers,
        };
        if self.returns[group] == Some(joined) {
            return Vec::new();
        }
        self.returns[group] = Some(joined);
        self.callers[group].iter().copied().collect()
    }

    /// Treat two groups as one. Gives the callers that this affects.
    fn merge(&mut self, a: usize, b: usize) -> Vec<HunkAddress> {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return Vec::new();
        }
        let (large, small) = if self.callers[a].len() < self.callers[b].len() {
            (b, a)
        } else {
            (a, b)
        };
        self.parent[small] = large;
        let moved = std::mem::take(&mut self.callers[small]);
        let mut affected: Vec<_> = moved.iter().copied().collect();
        self.callers[large].extend(moved);
        if let Some(returns) = self.returns[small].take() {
            affected.extend(self.add_return(large, &returns));
        }
        affected
    }
}

/// Locations to run, each queued once.
#[derive(Default)]
struct Queue {
    order: VecDeque<HunkAddress>,
    queued: BTreeSet<HunkAddress>,
}

impl Queue {
    fn push(&mut self, at: HunkAddress) {
        if self.queued.insert(at) {
            self.order.push_back(at);
        }
    }

    fn pop(&mut self) -> Option<HunkAddress> {
        let at = self.order.pop_front()?;
        self.queued.remove(&at);
        Some(at)
    }
}

/// Add a way to arrive at a location. Returns whether it brings news.
fn arrive(states: &mut States, at: HunkAddress, state: &State) -> bool {
    match states.get_mut(&at) {
        Some(known) => known.join(state),
        None => {
            states.insert(at, state.clone());
            true
        }
    }
}

impl Program<'_> {
    fn find_joins(&self) -> BTreeSet<HunkAddress> {
        let mut joins = self.flow.rejoined.clone();
        joins.extend(self.flow.functions.keys());
        for (&at, inst) in &self.flow.instructions {
            let exits = exits(inst);
            joins.extend(self.targets(at, inst));
            // Start again after a call, where the state depends on more
            // than the code before it
            if exits.call {
                joins.insert(after(at, inst));
            }
        }
        joins
    }

    /// The code that an instruction jumps to, as far as it is known.
    fn targets(&self, at: HunkAddress, inst: &Instruction) -> Vec<HunkAddress> {
        let Some(index) = exits(inst).target else {
            return Vec::new();
        };
        let direct = Some(index)
            .filter(|&index| is_direct(&inst.operands[index]))
            .and_then(|index| self.reference(at, inst, index));
        match (direct, self.flow.dispatches.get(&at)) {
            (Some(target), _) => vec![target],
            (None, Some(targets)) => targets.iter().copied().collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .filter(|target| self.flow.instructions.contains_key(target))
        .collect()
    }

    fn reference(&self, at: HunkAddress, inst: &Instruction, index: usize) -> Option<HunkAddress> {
        let relocations = self.relocations(at)?;
        let reference = operand_reference(inst, index, OperandPart::Main, at.hunk, relocations)?;
        location(reference)
    }

    fn relocations(&self, at: HunkAddress) -> Option<&Relocations> {
        Some(&self.relocations[*self.positions.get(&at.hunk)?])
    }

    fn reset_steps(&mut self) {
        self.steps_left = 1000 + self.flow.instructions.len() * 100;
    }

    /// Work out what each function does to the registers of its caller.
    ///
    /// `None` if that takes too long.
    fn find_returns(&mut self) -> Option<Returns> {
        self.reset_steps();
        let mut groups = Groups::default();
        let mut owners: BTreeMap<HunkAddress, usize> = BTreeMap::new();
        let mut states = States::new();
        let mut queue = Queue::default();
        let entry = State::at_entry(std::array::from_fn(Value::Entry));
        for &function in self.flow.functions.keys() {
            owners.insert(function, groups.add());
            states.insert(function, entry.clone());
            queue.push(function);
        }
        for &at in &self.flow.rejoined {
            owners.entry(at).or_insert_with(|| groups.add());
            arrive(&mut states, at, &State::unknown());
            queue.push(at);
        }

        while let Some(start) = queue.pop() {
            let group = owners[&start];
            let mut state = states[&start].clone();
            let mut at = start;
            loop {
                self.steps_left = self.steps_left.checked_sub(1)?;
                let step = match self.flow.instructions.get(&at) {
                    Some(inst) => self.execute(at, inst, &mut state, None),
                    None => {
                        state.call_unknown();
                        Step::Return
                    }
                };
                let (next, targets) = match step {
                    Step::Next => (true, Vec::new()),
                    Step::Branch { next, targets } => (next, targets),
                    Step::Call(functions) => {
                        let mut returned: Option<[Value; 16]> = None;
                        for function in functions {
                            let group = groups.find(owners[&function]);
                            groups.callers[group].insert(start);
                            returned = match (returned, groups.returns[group]) {
                                (Some(a), Some(b)) => {
                                    Some(std::array::from_fn(|i| a[i].join(b[i])))
                                }
                                (a, b) => a.or(b),
                            };
                        }
                        // Until it returns, there is nothing after the call
                        let Some(returned) = returned else {
                            break;
                        };
                        state.call(&returned);
                        (true, Vec::new())
                    }
                    Step::Return => {
                        let registers = state.returned();
                        let affected = groups.add_return(group, &registers);
                        affected.into_iter().for_each(|at| queue.push(at));
                        break;
                    }
                    Step::Stop => break,
                };
                let following = self.flow.instructions.get(&at).map(|inst| after(at, inst));
                let mut reached = targets;
                match following.filter(|_| next) {
                    Some(following) if self.joins.contains(&following) => {
                        reached.push(following);
                        at = following;
                    }
                    Some(following) => at = following,
                    None => {}
                }
                let leaves = !next || reached.contains(&at);
                for target in reached {
                    if arrive(&mut states, target, &state) {
                        queue.push(target);
                    }
                    let owner = *owners.entry(target).or_insert(group);
                    let affected = groups.merge(owner, group);
                    affected.into_iter().for_each(|at| queue.push(at));
                }
                if leaves {
                    break;
                }
            }
        }

        let functions = self.flow.functions.keys();
        Some(
            functions
                .map(|&at| {
                    let group = groups.find(owners[&at]);
                    (at, groups.returns[group])
                })
                .collect(),
        )
    }

    /// The state in a function that something unknown may call.
    fn called_from_anywhere(&self) -> State {
        let mut state = State::unknown();
        state.registers[A4] = self.globals;
        state
    }

    /// The value of A4, if every function that is called with a known address
    /// in it is called with the same one.
    fn find_globals(&self, states: &States) -> Value {
        let mut found = Value::Unknown;
        for function in self.flow.functions.keys() {
            let value = states.get(function).map(|state| state.registers[A4]);
            match value {
                Some(Value::Address(_)) if found == Value::Unknown => {
                    found = value.unwrap_or(found)
                }
                Some(Value::Address(_)) if value != Some(found) => return Value::Unknown,
                _ => {}
            }
        }
        found
    }

    /// Work out what registers hold wherever code can arrive from elsewhere.
    /// This leaves out code that nothing refers to.
    ///
    /// `None` if that takes too long.
    fn find_states(&mut self, returns: &Returns) -> Option<States> {
        self.reset_steps();
        let mut states = States::new();
        let mut queue = Queue::default();
        for &function in self.flow.functions.keys() {
            let state = if self.flow.start == Some(function) {
                State::unknown()
            } else if self.flow.entries.contains(&function)
                || self.flow.pointers.contains(&function)
                || self.flow.exported.contains(&function)
            {
                self.called_from_anywhere()
            } else {
                continue;
            };
            states.insert(function, state);
            queue.push(function);
        }
        for &at in &self.flow.rejoined {
            states.insert(at, State::unknown());
            queue.push(at);
        }

        while let Some(start) = queue.pop() {
            let mut state = states[&start].clone();
            let mut at = start;
            while let Some(inst) = self.flow.instructions.get(&at) {
                self.steps_left = self.steps_left.checked_sub(1)?;
                let step = self.execute(at, inst, &mut state, None);
                let (next, mut reached) = match step {
                    Step::Next => (true, Vec::new()),
                    Step::Branch { next, targets } => (next, targets),
                    Step::Call(functions) => {
                        let entry = state.passed_on();
                        for &function in &functions {
                            if arrive(&mut states, function, &entry) {
                                queue.push(function);
                            }
                        }
                        state.call_any(&functions, returns);
                        (true, Vec::new())
                    }
                    Step::Return | Step::Stop => break,
                };
                let following = after(at, inst);
                let joins = next && self.joins.contains(&following);
                reached.extend(joins.then_some(following));
                for target in reached {
                    if arrive(&mut states, target, &state) {
                        queue.push(target);
                    }
                }
                if joins || !next {
                    break;
                }
                at = following;
            }
        }
        Some(states)
    }

    /// Run every instruction once with what is known about it.
    fn record(&mut self, states: &States, returns: &Returns) -> Results {
        let mut results = Results::default();
        let mut state = State::unknown();
        let mut expected = None;
        for (&at, inst) in &self.flow.instructions {
            if let Some(known) = states.get(&at) {
                state = known.clone();
            } else if expected != Some(at) || self.joins.contains(&at) {
                state = self.called_from_anywhere();
            }
            let step = self.execute(at, inst, &mut state, Some(&mut results));
            if let Step::Call(functions) = step {
                state.call_any(&functions, returns);
            }
            expected = exits(inst).next.then(|| after(at, inst));
        }
        results
    }
}

/// The location that a reference means. It can be outside its hunk.
fn location(reference: Reference) -> Option<HunkAddress> {
    Some(HunkAddress {
        hunk: reference.hunk,
        offset: u32::try_from(reference.offset).ok()?,
    })
}

impl Program<'_> {
    /// Apply the effect of an instruction, apart from what a called function
    /// does. `results` collects what this shows about the program.
    fn execute(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        state: &mut State,
        results: Option<&mut Results>,
    ) -> Step {
        let mut results = Recorder { at, results };
        let long = inst.size == Some(Size::Long);
        match (inst.mnemonic, &inst.operands[..]) {
            (Mnemonic::Move | Mnemonic::Movea | Mnemonic::Moveq, [_, destination]) => {
                let mut value = self.read(at, inst, 0, state, &mut results);
                if let (Mnemonic::Movea, Value::Number(number)) = (inst.mnemonic, value) {
                    results.fixed(number);
                    if !long {
                        value = Value::Number(number as u16 as i16 as u32);
                    }
                } else if !long && inst.mnemonic != Mnemonic::Moveq {
                    value = Value::Unknown;
                }
                match direct(destination) {
                    Some(register) => state.registers[register] = value,
                    None => self.write(at, inst, 1, value, state, &mut results),
                }
            }
            (Mnemonic::Lea, [_, destination]) => {
                let place = self.place(at, inst, 0, state, &mut results);
                if let Some(register) = direct(destination) {
                    state.registers[register] = address(place);
                }
            }
            (Mnemonic::Pea, [_]) => {
                let place = self.place(at, inst, 0, state, &mut results);
                state.push(address(place));
            }
            (Mnemonic::Clr, [destination]) => match direct(destination) {
                Some(register) if long => state.registers[register] = Value::Number(0),
                Some(register) => state.registers[register] = Value::Unknown,
                None => self.write(at, inst, 0, Value::Number(0), state, &mut results),
            },
            (
                Mnemonic::Adda
                | Mnemonic::Add
                | Mnemonic::Addi
                | Mnemonic::Addq
                | Mnemonic::Suba
                | Mnemonic::Sub
                | Mnemonic::Subi
                | Mnemonic::Subq,
                [_, destination],
            ) if direct(destination).is_some() => {
                let register = direct(destination).unwrap_or_default();
                let amount = match self.read(at, inst, 0, state, &mut results) {
                    Value::Number(number) if long => Some(i64::from(number as i32)),
                    // The whole of an address register changes
                    Value::Number(number) if register >= 8 => Some(i64::from(number as u16 as i16)),
                    _ => None,
                };
                let subtracts = matches!(
                    inst.mnemonic,
                    Mnemonic::Suba | Mnemonic::Sub | Mnemonic::Subi | Mnemonic::Subq
                );
                state.registers[register] = match amount {
                    Some(amount) if subtracts => state.registers[register].plus(-amount),
                    Some(amount) => state.registers[register].plus(amount),
                    None => Value::Unknown,
                };
            }
            (Mnemonic::Exg, [a, b]) => {
                if let (Some(a), Some(b)) = (direct(a), direct(b)) {
                    state.registers.swap(a, b);
                }
            }
            (Mnemonic::Link, [frame, Operand::Ea(EffectiveAddress::Immediate(size))]) => {
                let size = match inst.size {
                    Some(Size::Word) => i64::from(*size as u16 as i16),
                    _ => i64::from(*size as i32),
                };
                if let Some(register) = direct(frame) {
                    state.push(state.registers[register]);
                    state.registers[register] = state.registers[SP];
                    // The linker replaces a size that is a symbol
                    state.registers[SP] = match self.is_operand_relocated(at, inst, 1) {
                        true => Value::Unknown,
                        false => state.registers[SP].plus(size),
                    };
                }
            }
            (Mnemonic::Unlk, [frame]) => {
                if let Some(register) = direct(frame) {
                    state.registers[SP] = state.registers[register];
                    let value = state.pop();
                    state.registers[register] = value;
                }
            }
            (Mnemonic::Movem, _) => self.move_many(at, inst, state, &mut results),
            (Mnemonic::Bsr | Mnemonic::Jsr | Mnemonic::Jmp, _) => {
                return self.jump(at, inst, state, &mut results);
            }
            (
                Mnemonic::Bra
                | Mnemonic::Bcc
                | Mnemonic::Dbcc
                | Mnemonic::Fbcc
                | Mnemonic::Fdbcc
                | Mnemonic::Pbcc
                | Mnemonic::Pdbcc,
                operands,
            ) => {
                // Only the counter of a loop is a register
                if let Some(counter) = direct(&operands[0]) {
                    state.registers[counter] = Value::Unknown;
                }
                let targets = self.targets(at, inst);
                let next = exits(inst).next;
                if targets.is_empty() && !next {
                    state.call_unknown();
                    return Step::Return;
                }
                return Step::Branch { next, targets };
            }
            (Mnemonic::Rts | Mnemonic::Rtr, _) => {
                if state.registers[SP] != Value::Stack(0) || inst.mnemonic == Mnemonic::Rtr {
                    state.registers[SP] = Value::Unknown;
                }
                return Step::Return;
            }
            (Mnemonic::Rtd, [Operand::Ea(EffectiveAddress::Immediate(size))]) => {
                state.registers[SP] = match state.registers[SP] {
                    Value::Stack(0) if !self.is_operand_relocated(at, inst, 0) => {
                        Value::Stack(i64::from(*size as u16 as i16))
                    }
                    _ => Value::Unknown,
                };
                return Step::Return;
            }
            (
                Mnemonic::Rte | Mnemonic::Rtm | Mnemonic::Illegal | Mnemonic::Dc | Mnemonic::TrapA,
                _,
            ) => return Step::Stop,
            (Mnemonic::Trap | Mnemonic::Callm, _) => state.call_unknown(),
            _ => self.change(at, inst, state, &mut results),
        }
        Step::Next
    }

    /// Apply an instruction whose results are not worth following.
    fn change(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) {
        let written = written_operand(inst);
        for index in 0..inst.operands.len() {
            if Some(index) == written {
                self.write(at, inst, index, Value::Unknown, state, results);
            } else {
                self.read(at, inst, index, state, results);
            }
        }
        let changed = result_registers(inst);
        for (register, value) in state.registers.iter_mut().enumerate() {
            if changed & 1 << register != 0 {
                *value = Value::Unknown;
            }
        }
    }

    fn move_many(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) {
        let size: i64 = if inst.size == Some(Size::Long) { 4 } else { 2 };
        match &inst.operands[..] {
            [Operand::RegisterList(mask), Operand::Ea(ea)] => {
                let mut registers: Vec<usize> =
                    (0..16).filter(|bit| mask & 1 << bit != 0).collect();
                let length = size * registers.len() as i64;
                if let EffectiveAddress::AddressPreDecrement(base) = ea {
                    // The list is in reverse, so this puts it in memory order
                    registers = registers.iter().rev().map(|bit| 15 - bit).collect();
                    let values: Vec<Value> =
                        registers.iter().map(|&r| state.registers[r]).collect();
                    let base = 8 + usize::from(*base);
                    state.registers[base] = state.registers[base].plus(-length);
                    let place = offset_from(state.registers[base], 0);
                    self.store_many(place, size, &values, state, results);
                } else {
                    let values: Vec<Value> =
                        registers.iter().map(|&r| state.registers[r]).collect();
                    let place = self.place(at, inst, 1, state, results);
                    self.store_many(place, size, &values, state, results);
                }
            }
            [Operand::Ea(ea), Operand::RegisterList(mask)] => {
                let registers: Vec<usize> = (0..16).filter(|bit| mask & 1 << bit != 0).collect();
                let place = match ea {
                    EffectiveAddress::AddressPostIncrement(base) => {
                        let base = 8 + usize::from(*base);
                        let place = offset_from(state.registers[base], 0);
                        let length = size * registers.len() as i64;
                        state.registers[base] = state.registers[base].plus(length);
                        place
                    }
                    _ => self.place(at, inst, 0, state, results),
                };
                let stepped = match ea {
                    EffectiveAddress::AddressPostIncrement(base) => Some(8 + usize::from(*base)),
                    _ => None,
                };
                for (index, &register) in registers.iter().enumerate() {
                    let value = match size {
                        4 => self.load(moved(place, 4 * index as i64), state),
                        _ => Value::Unknown,
                    };
                    // The address wins over a value loaded into its register
                    if stepped != Some(register) {
                        state.registers[register] = value;
                    }
                }
            }
            _ => {}
        }
    }

    fn store_many(
        &mut self,
        place: Place,
        size: i64,
        values: &[Value],
        state: &mut State,
        results: &mut Recorder<'_>,
    ) {
        let whole = if size == 4 { Size::Long } else { Size::Word };
        for (index, &value) in values.iter().enumerate() {
            let place = moved(place, size * index as i64);
            store(place, Some(whole), value, state, results);
        }
    }

    /// A call, or a jump that may leave the program.
    fn jump(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) -> Step {
        let call = exits(inst).call;
        let mut targets = self.targets(at, inst);
        if targets.is_empty() && inst.mnemonic != Mnemonic::Bsr {
            let place = self.place(at, inst, 0, state, &mut Recorder::none(at));
            match place {
                Place::Hunk(target) if self.flow.functions.contains_key(&target) => {
                    targets.push(target);
                }
                Place::Base(library, offset) => {
                    if let Ok(offset) = i16::try_from(offset) {
                        let library = self.names[library].clone();
                        results.note(Note::Call { library, offset });
                    }
                    self.call_vector(library, offset, state, results);
                    return if call { Step::Next } else { Step::Return };
                }
                Place::Fixed(address) => results.fixed(address),
                _ => {}
            }
            // Calls with this form go to a library, even if it is not known
            // which one
            if let Operand::Ea(EffectiveAddress::AddressDisplacement(6, offset)) = inst.operands[0]
            {
                // In an object file, the name of the vector can be a symbol
                if let Some(vector) = self.external(at, inst, 0) {
                    match state.registers[A6] {
                        Value::Base(library) => {
                            let offset = lookup_offset(&self.names[library], vector);
                            self.call_vector(library, offset.into(), state, results);
                        }
                        _ => state.call_library(),
                    }
                    return if call { Step::Next } else { Step::Return };
                }
                if offset < 0 && offset % 6 == 0 {
                    state.call_library();
                    return if call { Step::Next } else { Step::Return };
                }
            }
        }
        match (targets.is_empty(), call) {
            (false, true) => Step::Call(targets),
            (false, false) => Step::Branch {
                next: false,
                targets,
            },
            (true, _) => {
                state.call_unknown();
                if call {
                    Step::Next
                } else {
                    Step::Return
                }
            }
        }
    }

    /// Call a function of a known library.
    fn call_vector(
        &mut self,
        library: usize,
        offset: i64,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) {
        let [a0, a1] = [state.registers[8], state.registers[9]];
        state.call_library();
        if library != 0 {
            return;
        }
        match offset as i32 {
            OPEN_LIBRARY | OLD_OPEN_LIBRARY | OPEN_RESOURCE => {
                if let Some(base) = self.name_at(a1) {
                    state.registers[0] = Value::Base(base);
                }
            }
            OPEN_DEVICE => {
                let base = self.name_at(a0).map_or(Value::Unknown, Value::Base);
                let field = offset_from(a1, IO_DEVICE);
                store(field, Some(Size::Long), base, state, results);
            }
            _ => {}
        }
    }

    /// Read the name of a library. `.library` is left out.
    fn name_at(&mut self, value: Value) -> Option<usize> {
        let Value::Address(at) = value else {
            return None;
        };
        let data = &self.file.hunks[*self.positions.get(&at.hunk)?].data;
        let rest = data.get(at.offset as usize..)?;
        let text = &rest[..rest.iter().take(64).position(|&byte| byte == 0)?];
        if text.is_empty() || !text.iter().all(u8::is_ascii_graphic) {
            return None;
        }
        let text = String::from_utf8_lossy(text);
        let name = text.strip_suffix(".library").unwrap_or(&text);
        Some(self.base(name))
    }

    /// The index of a library's name.
    fn base(&mut self, name: &str) -> usize {
        match self.bases.get(name) {
            Some(&known) => known,
            None => {
                self.bases.insert(name.to_string(), self.names.len());
                self.names.push(name.to_string());
                self.names.len() - 1
            }
        }
    }

    /// The value of an operand. Only longwords from memory are followed.
    fn read(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) -> Value {
        let operand = &inst.operands[index];
        if let Some(register) = direct(operand) {
            return state.registers[register];
        }
        match operand {
            Operand::QuickImmediate(number) => Value::Number(u32::from(*number)),
            Operand::MoveqImmediate(number) => Value::Number(*number as u32),
            Operand::Ea(EffectiveAddress::Immediate(number)) => {
                let is_address = self
                    .relocations(at)
                    .is_some_and(|relocations| relocations.is_address(inst, index));
                match self.reference(at, inst, index) {
                    Some(target) if is_address => Value::Address(target),
                    Some(_) => Value::Unknown,
                    None if self.is_relocated(at, inst) => Value::Unknown,
                    None => Value::Number(*number),
                }
            }
            Operand::Ea(_) => {
                let place = self.place(at, inst, index, state, results);
                if inst.size != Some(Size::Long) {
                    Value::Unknown
                } else if let Some(library) = self.external_base(at, inst, index) {
                    Value::Base(self.base(library))
                } else {
                    self.load(place, state)
                }
            }
            _ => Value::Unknown,
        }
    }

    /// The symbol of another unit that an operand refers to.
    fn external(&self, at: HunkAddress, inst: &Instruction, index: usize) -> Option<&str> {
        let relocations = self.relocations(at)?;
        match operand_target(inst, index, OperandPart::Main, at.hunk, relocations)? {
            Target::External(name, 0) => Some(name),
            _ => None,
        }
    }

    /// The library whose base an operand loads from a variable in another unit,
    /// going by the variable's name.
    fn external_base(
        &self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
    ) -> Option<&'static str> {
        let operand = &inst.operands[index];
        let is_variable = is_direct(operand)
            || matches!(
                operand,
                Operand::Ea(
                    EffectiveAddress::AddressDisplacement(..) | EffectiveAddress::AbsoluteShort(_)
                )
            );
        library_of_variable(self.external(at, inst, index).filter(|_| is_variable)?)
    }

    /// Store a value in an operand, if it is in memory.
    fn write(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
        value: Value,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) {
        let in_memory = matches!(&inst.operands[index], Operand::Ea(ea)
            if !matches!(ea, EffectiveAddress::Immediate(_)))
            && direct(&inst.operands[index]).is_none();
        if in_memory {
            let place = self.place(at, inst, index, state, results);
            match wide_store(inst) {
                Some(bytes) => clobber(place, bytes, state, results),
                None => store(place, inst.size, value, state, results),
            }
        }
    }

    fn is_relocated(&self, at: HunkAddress, inst: &Instruction) -> bool {
        self.relocations(at).is_some_and(|r| r.touch(inst))
    }

    /// Whether the number in an operand is relocated.
    fn is_operand_relocated(&self, at: HunkAddress, inst: &Instruction, index: usize) -> bool {
        self.relocations(at)
            .is_some_and(|r| r.is_relocated(inst, index))
    }

    /// Where a memory operand is, moving `(An)+` and `-(An)` along.
    fn place(
        &mut self,
        at: HunkAddress,
        inst: &Instruction,
        index: usize,
        state: &mut State,
        results: &mut Recorder<'_>,
    ) -> Place {
        let Operand::Ea(ea) = &inst.operands[index] else {
            return Place::Unknown;
        };
        let register = |n: u8| 8 + usize::from(n);
        let step = |register: usize| match (inst.mnemonic, inst.size) {
            (Mnemonic::Fmovem, _) => fmovem_length(inst),
            (Mnemonic::Pack | Mnemonic::Unpk, _) | (_, None) => None,
            // The stack pointer stays even
            (_, Some(Size::Byte)) if register == SP => Some(2),
            (_, Some(size)) => Some(i64::from(size.bytes())),
        };
        let place = match *ea {
            EffectiveAddress::AddressIndirect(n) => offset_from(state.registers[register(n)], 0),
            // The linker replaces the displacement
            EffectiveAddress::AddressDisplacement(..) | EffectiveAddress::AbsoluteShort(_)
                if self.is_operand_relocated(at, inst, index) =>
            {
                self.reference(at, inst, index)
                    .map_or(Place::Unknown, Place::Hunk)
            }
            EffectiveAddress::AddressDisplacement(n, displacement) => {
                offset_from(state.registers[register(n)], displacement.into())
            }
            EffectiveAddress::AddressPostIncrement(n) => {
                let value = &mut state.registers[register(n)];
                let place = offset_from(*value, 0);
                *value = step(register(n)).map_or(Value::Unknown, |step| value.plus(step));
                place
            }
            EffectiveAddress::AddressPreDecrement(n) => {
                let value = &mut state.registers[register(n)];
                *value = step(register(n)).map_or(Value::Unknown, |step| value.plus(-step));
                offset_from(*value, 0)
            }
            EffectiveAddress::AbsoluteShort(address) => Place::Fixed(address as i16 as u32),
            EffectiveAddress::AbsoluteLong(address) => match self.reference(at, inst, index) {
                Some(target) => Place::Hunk(target),
                None if self.is_relocated(at, inst) => Place::Unknown,
                None => Place::Fixed(address),
            },
            EffectiveAddress::AddressBaseDisplacement {
                reg,
                base_suppressed: false,
                base_disp,
                index_reg: None,
                ..
            } if !self.is_relocated(at, inst) => {
                offset_from(state.registers[register(reg)], base_disp.into())
            }
            _ if is_direct(&inst.operands[index]) => self
                .reference(at, inst, index)
                .map_or(Place::Unknown, Place::Hunk),
            _ => Place::Unknown,
        };
        match place {
            Place::Fixed(address) => results.fixed(address),
            Place::Base(library, offset) if offset >= 0 => {
                if let Ok(offset) = i16::try_from(offset) {
                    let library = self.names[library].clone();
                    results.note(Note::Field { library, offset });
                }
            }
            _ => {}
        }
        place
    }

    /// Read a longword from memory.
    fn load(&self, place: Place, state: &State) -> Value {
        match place {
            Place::Stack(at) => state.stack.get(&at).copied().unwrap_or(Value::Unknown),
            // Address 4 always holds the base of exec.library
            Place::Fixed(4) => Value::Base(0),
            Place::Hunk(at) => self.load_long(at).unwrap_or(Value::Unknown),
            _ => Value::Unknown,
        }
    }

    /// Whether a location is a variable that other units can change, or part of
    /// one. Its size is not known, so it can go on up to the next symbol or
    /// instruction.
    fn is_exported_variable(&self, at: HunkAddress) -> bool {
        let start = HunkAddress { offset: 0, ..at };
        let Some((&symbol, &exported)) = self.symbols.range(start..=at).next_back() else {
            return false;
        };
        exported && self.flow.instructions.range(symbol..=at).next().is_none()
    }

    fn load_long(&self, at: HunkAddress) -> Option<Value> {
        let memory = self.memory.as_ref()?;
        let near = HunkAddress {
            offset: at.offset.saturating_sub(3),
            ..at
        }..=HunkAddress {
            offset: at.offset.checked_add(3)?,
            ..at
        };
        if memory.parts.range(near.clone()).next().is_some()
            || memory.longs.range(near).any(|(&other, _)| other != at)
        {
            return None;
        }
        let position = *self.positions.get(&at.hunk)?;
        let data = &self.file.hunks[position].data;
        let relocations = &self.relocations[position];
        let start = match relocations.get(at.offset) {
            Some(site) if site.is_address() => {
                Value::Address(location(read_pointer(data, at.offset, relocations)?)?)
            }
            None if !relocations.overlap(at.offset, 4) => Value::Number(read_long(data, at.offset)),
            _ => return None,
        };
        let zero = Value::Number(0);
        // Another unit may have changed it before this code runs. What this
        // unit stores there is better evidence
        let start = match self.is_exported_variable(at) {
            true if memory.longs.get(&at).is_none_or(|&stored| stored == zero) => return None,
            _ => start,
        };
        match memory.longs.get(&at).copied().unwrap_or(zero) {
            stored if stored == zero => Some(start).filter(|&start| start != zero),
            stored if start == zero => Some(stored),
            stored => Some(start.join(stored)),
        }
    }
}

/// Passes on what an instruction shows, if anyone wants to know.
struct Recorder<'a> {
    at: HunkAddress,
    results: Option<&'a mut Results>,
}

impl Recorder<'_> {
    fn none(at: HunkAddress) -> Self {
        Recorder { at, results: None }
    }

    fn note(&mut self, note: Note) {
        if let Some(results) = &mut self.results {
            let notes = results.notes.entry(self.at).or_default();
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }

    fn fixed(&mut self, address: u32) {
        self.note(Note::Fixed(address));
    }
}

fn store(
    place: Place,
    size: Option<Size>,
    value: Value,
    state: &mut State,
    results: &mut Recorder<'_>,
) {
    match place {
        Place::Stack(at) => {
            let size = size.map_or(4, |size| i64::from(size.bytes()));
            state.store(at, size, value);
        }
        Place::Hunk(at) => {
            if let Some(results) = &mut results.results {
                // These only mean something inside one function
                let value = match value {
                    Value::Entry(_) | Value::Stack(_) => Value::Unknown,
                    known => known,
                };
                results.stored.store(at, size, value);
            }
        }
        _ => {}
    }
}

/// Store something unknown in a range of bytes, counted from a place.
fn clobber(place: Place, bytes: Range<i64>, state: &mut State, results: &mut Recorder<'_>) {
    if bytes.is_empty() {
        return;
    }
    match place {
        Place::Stack(at) => {
            state.store(at + bytes.start, bytes.end - bytes.start, Value::Unknown);
        }
        Place::Hunk(at) => {
            if let Some(results) = &mut results.results {
                let start = at.offset.saturating_add_signed(bytes.start as i32);
                let end = at.offset.saturating_add_signed(bytes.end as i32);
                let start = HunkAddress {
                    offset: start,
                    ..at
                };
                results.stored.clobber(start, end - start.offset);
            }
        }
        _ => {}
    }
}

/// The register that an operand names, counting A0 as 8.
fn direct(operand: &Operand) -> Option<usize> {
    match *operand {
        Operand::Ea(EffectiveAddress::DataDirect(n)) => Some(n.into()),
        Operand::Ea(EffectiveAddress::AddressDirect(n)) => Some(8 + usize::from(n)),
        _ => None,
    }
}

fn offset_from(base: Value, distance: i64) -> Place {
    match base {
        Value::Base(library) => Place::Base(library, distance),
        _ => match base.plus(distance) {
            Value::Stack(at) => Place::Stack(at),
            Value::Address(at) => Place::Hunk(at),
            Value::Number(address) => Place::Fixed(address),
            _ => Place::Unknown,
        },
    }
}

fn moved(place: Place, distance: i64) -> Place {
    match place {
        Place::Base(library, offset) => Place::Base(library, offset + distance),
        _ => offset_from(address(place), distance),
    }
}

/// The value of a register that points to a place.
fn address(place: Place) -> Value {
    match place {
        Place::Stack(at) => Value::Stack(at),
        Place::Hunk(at) => Value::Address(at),
        Place::Fixed(address) => Value::Number(address),
        Place::Base(library, 0) => Value::Base(library),
        Place::Base(..) | Place::Unknown => Value::Unknown,
    }
}
