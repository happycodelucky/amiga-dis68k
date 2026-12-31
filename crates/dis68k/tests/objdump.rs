//! Compares the text and length of instructions with GNU objdump.
//!
//! These tests are ignored by default, because they need objdump and take a
//! while. CI runs them:
//!
//! ```sh
//! cargo test -p dis68k --test objdump -- --ignored
//! ```
//!
//! They use `m68k-elf-objdump` (Homebrew: `m68k-elf-binutils`) or
//! `m68k-linux-gnu-objdump` (Ubuntu: `binutils-m68k-linux-gnu`), or the program
//! that `OBJDUMP` names.
//!
//! Both sides are rewritten into one form before they are compared, because
//! objdump writes `%a0@(4)` for `(4,a0)`. Only instructions that both decode
//! are compared. Whether an opcode is legal is a matter for `opcode_sweep.rs`,
//! because objdump accepts many reserved encodings.

use dis68k::output::formatter::{format_instruction, FormatOptions};
use dis68k::{
    decode_instruction, CpuVariant, EffectiveAddress, Instruction, Mnemonic, Operand, Size,
};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

/// Words for each instruction. The longest has 11, so if objdump gets out of
/// step in one slot, it is in step again at the next.
const SLOT_WORDS: usize = 24;
const SLOT: usize = SLOT_WORDS * 2;

/// The objdump to use.
fn objdump() -> String {
    let works = |program: &str| {
        let output = Command::new(program).arg("--version").output();
        output.is_ok_and(|output| output.status.success())
    };
    if let Ok(program) = std::env::var("OBJDUMP") {
        assert!(works(&program), "cannot run OBJDUMP={program}");
        return program;
    }
    let known = ["m68k-elf-objdump", "m68k-linux-gnu-objdump"];
    let found = known.into_iter().find(|program| works(program));
    found
        .expect("needs m68k-elf-objdump or m68k-linux-gnu-objdump")
        .to_string()
}

/// Pseudorandom words, the same on every run.
struct Words(u64);

impl Words {
    fn next(&mut self) -> u16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as u16
    }
}

/// Instructions to compare, each in a slot of its own.
struct Input {
    bytes: Vec<u8>,
    random: Words,
}

impl Input {
    fn new() -> Self {
        Input {
            bytes: Vec::new(),
            random: Words(0x9E37_79B9_7F4A_7C15),
        }
    }

    /// Add an opcode, the words given, and random words with only the bits in
    /// `mask`. Zeros fill the slot after the instruction, because objdump
    /// prints nothing for them.
    fn add(&mut self, opcode: u16, words: &[u16], mask: u16) {
        let start = self.bytes.len();
        let mut put = |word: u16| self.bytes.extend(word.to_be_bytes());
        put(opcode);
        words.iter().for_each(|&word| put(word));
        for _ in words.len()..10 {
            // Never zero, so that objdump prints the start of the slot
            put(self.random.next() & mask | 1);
        }
        // If a length here is wrong, objdump still gives another one
        let slot = &self.bytes[start..];
        let decoded = CpuVariant::ALL.map(|cpu| decode_instruction(slot, 0, 0, cpu));
        let lengths = decoded.iter().flatten().map(|inst| inst.size_bytes.into());
        let length: usize = lengths.max().unwrap_or(0);
        self.bytes.truncate(start + length.max(4));
        // Skipping zeros can end in the middle of an instruction, so there are
        // some NOPs before the next slot
        self.bytes.resize(start + SLOT - 8, 0);
        self.bytes.extend([0x4E, 0x71].repeat(4));
    }
}

/// An instruction as objdump prints it: its length and text.
type Theirs = (usize, String);

/// Run objdump, and give the instruction at the start of each slot.
fn run_objdump(program: &str, cpu: CpuVariant, name: &str, input: &Input) -> Vec<Theirs> {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{cpu}.bin"));
    std::fs::write(&file, &input.bytes).unwrap();
    let mut child = Command::new(program)
        .args(["-D", "-b", "binary", "-m"])
        .arg(format!("m68k:{cpu}"))
        .arg(format!("--insn-width={SLOT}"))
        .arg(&file)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut found = Vec::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        // "   30:<tab>4e75<tab>rts"
        let mut fields = line.splitn(3, '\t');
        let (Some(at), Some(hex), Some(text)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Ok(at) = usize::from_str_radix(at.trim().trim_end_matches(':'), 16) else {
            continue;
        };
        if at % SLOT == 0 {
            assert_eq!(at, found.len() * SLOT, "objdump left out a slot");
            let digits = hex.chars().filter(char::is_ascii_hexdigit).count();
            found.push((digits / 2, text.to_string()));
        }
    }
    assert!(child.wait().unwrap().success());
    std::fs::remove_file(&file).unwrap();
    assert_eq!(found.len() * SLOT, input.bytes.len());
    found
}

/// Split at commas that are not inside brackets.
fn split(text: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    if !text.is_empty() {
        parts.push(&text[start..]);
    }
    parts
}

/// Read a number: `$1F`, `0x1f`, `-12`, or digits in the base given.
fn number(text: &str, base: u32) -> Option<u32> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let hex = digits.strip_prefix('$').or(digits.strip_prefix("0x"));
    let value = match hex {
        Some(hex) => u64::from_str_radix(hex, 16).ok()?,
        None => u64::from_str_radix(digits, base).ok()?,
    } as u32;
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

fn register(name: &str) -> String {
    match name {
        "sp" => "a7".into(),
        "fp" => "a6".into(),
        // A suppressed register has no effect, and objdump leaves it out
        // The 68030 has one name for this MMU register, and the 68851 another
        "psr" => "mmusr".into(),
        _ if name.starts_with("za") => String::new(),
        _ => name.into(),
    }
}

/// An operand that is a register, or has one or more in parentheses.
fn plain(text: &str) -> String {
    let mut result = String::new();
    for part in text.split_inclusive([':', '(', ')']) {
        let name = part.trim_end_matches([':', '(', ')']);
        result += &register(name);
        result += &part[name.len()..];
    }
    result
}

/// An index register: `d1.w*2` here, and `%d1:w:2` in objdump.
fn index(text: &str) -> String {
    let mut parts = text.split(['.', ':', '*']);
    let name = register(parts.next().unwrap_or_default());
    let size = parts.next().unwrap_or_default();
    format!("{name}.{size}*{}", parts.next().unwrap_or("1"))
}

/// The registers in a list such as `d0-d2/a6`, in order. A range can go from
/// `d` to `a`.
fn register_list(text: &str) -> Option<Vec<(&'static str, u32)>> {
    let place = |name: &str| {
        if let Some(control) = ["fpcr", "fpsr", "fpiar"].iter().find(|&&n| n == name) {
            return Some((*control, 0));
        }
        let name = register(name);
        let digit = name.chars().last()?.to_digit(10)?;
        match &name[..name.len() - 1] {
            "d" => Some(("", digit)),
            "a" => Some(("", digit + 8)),
            "fp" => Some(("fp", digit)),
            _ => None,
        }
    };
    let mut registers = Vec::new();
    for part in text.split('/') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let ((kind, first), (_, last)) = (place(first)?, place(last)?);
        registers.extend((first..=last).map(|n| (kind, n)));
    }
    registers.sort();
    Some(registers)
}

/// Whether two operands are the same list of registers.
fn same_registers(ours: &str, theirs: &str) -> bool {
    register_list(ours).is_some_and(|ours| Some(ours) == register_list(theirs))
}

/// Rewrite an operand as this program prints it. `pc` is what a PC-relative
/// operand counts from.
fn our_operand(text: &str, pc: u32) -> Option<String> {
    if text.starts_with('#') {
        return Some(text.into());
    }
    if let Some(address) = text.strip_prefix("($").and_then(|t| t.strip_suffix(").w")) {
        let address = u16::from_str_radix(address, 16).ok()?;
        return Some(format!("{:x}", address as i16 as u32));
    }
    if text.starts_with('$') {
        return Some(format!("{:x}", number(text, 16)?));
    }
    // `(a0)`, `(a0)+` and `-(a0)`, and the pairs of CAS2
    let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) else {
        return Some(plain(text));
    };
    let parts = split(inner);
    if parts.len() == 1 {
        return Some(plain(text));
    }
    let memory = |parts: &[&str]| {
        let base = register(parts[1]);
        let start = if base == "pc" { pc } else { 0 };
        let displacement = number(parts[0], 10)?.wrapping_add(start);
        let index = parts.get(2).map(|text| index(text)).unwrap_or_default();
        Some(format!("{displacement:x},{base},{index}"))
    };
    let Some(indirect) = parts[0].strip_prefix('[') else {
        return Some(format!("({})", memory(&parts)?));
    };
    let first = memory(&split(indirect.strip_suffix(']')?))?;
    let after = match parts[..] {
        [_, register, _] => index(register),
        _ => String::new(),
    };
    let outer = number(parts.last()?, 10)?;
    Some(format!("([{first}],{after},{outer:x})"))
}

/// Rewrite an operand as objdump prints it. In indexed operands it leaves out
/// the `0x` of displacements.
fn their_operand(text: &str, indexed: bool) -> Option<String> {
    let text = text.replace('%', "");
    if text.starts_with('#') {
        return Some(text);
    }
    if text.starts_with("0x") {
        return Some(format!("{:x}", number(&text, 16)?));
    }
    let Some((base, rest)) = text.split_once('@') else {
        return Some(plain(&text));
    };
    let base = register(base);
    match rest {
        "" => return Some(format!("({base})")),
        "+" => return Some(format!("({base})+")),
        "-" => return Some(format!("-({base})")),
        _ => {}
    }
    let part = |text: &str| {
        let (mut displacement, mut register) = (0, String::new());
        for item in text.split(',').filter(|item| !item.is_empty()) {
            if item.contains(':') {
                register = index(item);
            } else {
                displacement = number(item, if indexed { 16 } else { 10 })?;
            }
        }
        Some((displacement, register))
    };
    let rest = rest.strip_prefix('(')?.strip_suffix(')')?;
    let Some((first, second)) = rest.split_once(")@(") else {
        let (displacement, register) = part(rest)?;
        return Some(format!("({displacement:x},{base},{register})"));
    };
    let (displacement, register) = part(first)?;
    let (outer, after) = part(second)?;
    Some(format!(
        "([{displacement:x},{base},{register}],{after},{outer:x})"
    ))
}

/// Whether two immediates are the same in a field of this instruction.
fn same_immediate(inst: &Instruction, operand: &Operand, ours: &str, theirs: &str) -> bool {
    if let Some(value) = theirs.strip_prefix("0e") {
        // objdump cannot read packed decimal numbers
        if inst.size == Some(Size::Packed) {
            return true;
        }
        let bits = u128::from_str_radix(&ours[1..], 16).unwrap();
        let ours = match inst.size {
            Some(Size::Single) => f32::from_bits(bits as u32).into(),
            Some(Size::Double) => f64::from_bits(bits as u64),
            _ => {
                let exponent = (bits >> 80 & 0x7FFF) as i32 - 16383;
                let sign = if bits >> 95 == 1 { -1.0 } else { 1.0 };
                let mantissa = bits as u64 as f64 / 2f64.powi(63);
                sign * mantissa * 2f64.powi(exponent)
            }
        };
        let theirs: f64 = value.parse().unwrap_or(f64::NAN);
        return ours == theirs
            || (ours - theirs).abs() <= ours.abs() * 1e-5
            || !ours.is_finite() && !theirs.is_finite();
    }
    let (Some(ours), Some(theirs)) = (number(ours, 10), number(theirs, 10)) else {
        return false;
    };
    let mask = match (inst.size, operand) {
        (_, Operand::QuickImmediate(_) | Operand::MoveqImmediate(_)) => u32::MAX,
        (Some(Size::Byte), _) => 0xFF,
        (Some(Size::Word), _) => 0xFFFF,
        (Some(_), _) => u32::MAX,
        // Bit numbers, and the argument count of CALLM
        (None, _) if inst.mnemonic.name().starts_with(['b', 'c']) => 0xFF,
        (None, _) => 0xFFFF,
    };
    ours & mask == theirs & mask
}

/// Whether this program leaves out a size that objdump prints.
fn may_lack_size(mnemonic: Mnemonic) -> bool {
    use Mnemonic::*;
    matches!(
        mnemonic,
        Bra | Bsr
            | Bcc
            | Dbcc
            | Fbcc
            | Fdbcc
            | Pbcc
            | Pdbcc
            | MoveFromSr
            | MoveFromCcr
            | MoveToCcr
            | MoveToSr
            | MoveUsp
    )
}

/// Whether objdump can give the last operand twice.
fn may_repeat_operand(inst: &Instruction) -> bool {
    match inst.mnemonic {
        Mnemonic::Divs | Mnemonic::Divu => inst.size == Some(Size::Long),
        _ => matches!(inst.operands[..], [Operand::FloatRegister(_)]),
    }
}

/// Give each operand of objdump the form that it has here. objdump separates
/// some pairs with a comma, and leaves out the `#` of some numbers.
fn join_pairs(inst: &Instruction, pieces: Vec<String>) -> Vec<String> {
    let mut pieces = pieces.into_iter();
    let mut joined = Vec::new();
    for operand in &inst.operands {
        let Some(first) = pieces.next() else { break };
        let is_pair = matches!(
            operand,
            Operand::BitField { .. }
                | Operand::DataRegisterPair(..)
                | Operand::FloatRegisterPair(..)
                | Operand::IndirectPair(..)
        );
        let mut text = first;
        if is_pair && !text.contains(':') {
            text = format!("{text}:{}", pieces.next().unwrap_or_default());
        }
        if matches!(operand, Operand::IndirectPair(..)) {
            // `@(%d0)` or `%a0@`
            let registers = text
                .split(':')
                .map(|part| part.trim_matches(['@', '(', ')']));
            text = registers
                .map(|r| format!("({r})"))
                .collect::<Vec<_>>()
                .join(":");
        }
        if matches!(operand, Operand::BitField { .. }) && text.ends_with(":0") {
            // A width of 0 means 32
            text = text.replace(":0", ":32");
        }
        let in_braces = matches!(operand, Operand::BitField { .. } | Operand::KFactor(_));
        if in_braces && !text.starts_with('{') {
            text = format!("{{{text}}}");
        }
        if text.starts_with(|c: char| c.is_ascii_digit()) && !text.starts_with("0x") {
            text = format!("#{text}");
        }
        joined.push(text);
    }
    joined.extend(pieces);
    joined
}

/// Compare the text of an instruction. Gives what is different.
fn compare(inst: &Instruction, theirs: &str, cpu: CpuVariant) -> Result<(), String> {
    let formatted = format_instruction(inst, &FormatOptions::default());
    // Comments follow `|` or `;`, and names of addresses are in `<>`
    let theirs = theirs.split([';', '|', '<']).next().unwrap().trim();
    let (their_name, their_operands) = theirs.split_once(' ').unwrap_or((theirs, ""));

    let ours = &formatted.mnemonic;
    let (plain, size) = ours.split_once('.').unwrap_or((ours, ""));
    // With one register for both results, `divs.l` and `divsl.l` are the same
    let is_long_divide = may_repeat_operand(inst)
        && their_name.strip_suffix("ll") == Some(plain)
        && matches!(inst.operands[1], Operand::Ea(_));
    let same = is_long_divide || their_name == format!("{plain}{size}")
        // One of the two leaves out a size that is the only one possible
        || their_name == plain
        || size.is_empty()
            && may_lack_size(inst.mnemonic)
            && their_name.strip_suffix(['b', 's', 'w', 'l']) == Some(plain);
    if !same {
        return Err(format!("{ours} is {their_name}"));
    }

    // Separate `{...}` from the operand before it
    let pieces = |text: &str| -> Vec<String> {
        let mut pieces = Vec::new();
        for operand in split(text) {
            let (operand, part) = operand.split_at(operand.find('{').unwrap_or(operand.len()));
            pieces.push(operand.to_string());
            pieces.extend((!part.is_empty()).then(|| part.to_string()));
        }
        pieces
    };
    let ours = pieces(&formatted.operands);
    let mut theirs = join_pairs(inst, pieces(their_operands.trim()));
    // In objdump, `divs.l d1,d0` can be `divsll %d1,%d0,%d0`, and `fsin.x fp0`
    // is `fsinx %fp0,%fp0`
    if let ([.., first, second], true) = (&theirs[..], theirs.len() == ours.len() + 1) {
        if first == second && may_repeat_operand(inst) {
            theirs.pop();
        }
    }
    let different = Err(format!("operands of {}", formatted.mnemonic));
    if ours.len() != theirs.len() || ours.len() != inst.operands.len() {
        return different;
    }
    for (i, operand) in inst.operands.iter().enumerate() {
        let pc = inst.address + u32::from(inst.extension_offsets[i].unwrap_or(2));
        let indexed = !matches!(
            operand,
            Operand::Ea(EffectiveAddress::AddressDisplacement(..))
        );
        let (Some(ours), Some(mut theirs)) = (
            our_operand(&ours[i], pc),
            their_operand(&theirs[i], indexed),
        ) else {
            return different;
        };
        // These CPUs ignore the scale, but objdump prints it
        if cpu < CpuVariant::M68020 {
            for scale in ["*2", "*4", "*8"] {
                theirs = theirs.replace(scale, "*1");
            }
        }
        let same = match (ours.strip_prefix('#'), theirs.strip_prefix('#')) {
            (Some(ours), Some(theirs)) => same_immediate(inst, operand, ours, theirs),
            _ => ours == theirs || same_registers(&ours, &theirs),
        };
        if !same {
            return different;
        }
    }
    Ok(())
}

/// objdump reads only 2 bytes of an 8-byte PMOVE immediate, and none of the
/// immediate of FTRAPcc.
fn has_wrong_length_in_objdump(inst: &Instruction) -> bool {
    match inst.mnemonic {
        Mnemonic::Ftrapcc => !inst.operands.is_empty(),
        Mnemonic::Pmove => matches!(inst.operands[0], Operand::WideImmediate(_)),
        _ => false,
    }
}

/// Compare every slot, and fail with a list of the differences.
/// `least` is how many must be the same, so that the test cannot pass if one
/// side gives nothing but data.
fn check(program: &str, cpu: CpuVariant, name: &str, input: &Input, least: usize) {
    // kind of difference -> (how many, first example)
    let mut failures: BTreeMap<String, (u32, String)> = BTreeMap::new();
    let (mut same, mut only_ours, mut only_theirs) = (0, 0, 0);
    for (slot, (length, text)) in run_objdump(program, cpu, name, input).iter().enumerate() {
        let ours = decode_instruction(&input.bytes, slot * SLOT, 0, cpu)
            .ok()
            .filter(|inst| !matches!(inst.mnemonic, Mnemonic::Dc | Mnemonic::TrapA));
        let is_data = text.starts_with(".short") || text.starts_with("(bad)");
        let inst = match ours {
            Some(inst) if !is_data => inst,
            Some(_) => {
                only_ours += 1;
                continue;
            }
            None => {
                only_theirs += u32::from(!is_data);
                continue;
            }
        };
        let result = if has_wrong_length_in_objdump(&inst) {
            continue;
        } else if usize::from(inst.size_bytes) == *length {
            compare(&inst, text, cpu)
        } else {
            Err(format!("length of {}", inst.mnemonic.name()))
        };
        let Err(kind) = result else {
            same += 1;
            continue;
        };
        let ours = format_instruction(&inst, &FormatOptions::default());
        let example = format!(
            "{}: {} {} ({}), objdump: {text} ({length})",
            ours.hex_bytes, ours.mnemonic, ours.operands, inst.size_bytes
        );
        failures.entry(kind).or_insert((0, example)).0 += 1;
    }
    println!("{name} {cpu}: {same} same, {only_ours} only here, {only_theirs} only in objdump");
    if !failures.is_empty() {
        let list: Vec<String> = failures
            .iter()
            .map(|(what, (count, example))| format!("  {count:5}x {what}\n         {example}"))
            .collect();
        panic!("{name} on {cpu} differs from objdump\n{}", list.join("\n"));
    }
    assert!(same >= least, "{name} on {cpu}: compared only {same}");
}

fn check_all(program: &str, cpus: &[CpuVariant], name: &str, input: &Input, least: usize) {
    std::thread::scope(|scope| {
        for &cpu in cpus {
            scope.spawn(move || check(program, cpu, name, input, least));
        }
    });
}

/// Every opcode, with several kinds of extension words.
#[test]
#[ignore = "needs objdump for m68k"]
fn every_opcode() {
    let program = objdump();
    let mut input = Input::new();
    // Small numbers, brief index extensions, and everything
    for mask in [0x007F, 0xFEFF, 0xFFFF] {
        for opcode in 0..=0xFFFF {
            input.add(opcode, &[], mask);
        }
    }
    check_all(&program, &CpuVariant::ALL, "opcodes", &input, 130_000);
}

/// Instructions whose second word says what they do.
#[test]
#[ignore = "needs objdump for m68k"]
fn every_second_word() {
    let program = objdump();
    let mut input = Input::new();
    // CMP2, MOVES, CAS, MULU.L, DIVU.L, MOVEC and bit fields
    let integer = [
        0x00D1, 0x0E11, 0x0ED1, 0x4C01, 0x4C41, 0x4E7A, 0x4E7B, 0xE8D1, 0xE9C1, 0xEFC1,
    ];
    // The MMU and the FPU, with every word for a register and for memory
    for opcode in [0xF011, 0xF200, 0xF211] {
        for word in 0..=0xFFFF {
            input.add(opcode, &[word], 0xFEFF);
        }
    }
    // The other addressing modes, with some of the words
    let modes = [0x00, 0x08, 0x1A, 0x23, 0x2C, 0x38, 0x39, 0x3A, 0x3C];
    let coprocessors = [0xF000, 0xF200].map(|base| modes.map(|mode| base | mode));
    for opcode in integer
        .into_iter()
        .chain(coprocessors.into_iter().flatten())
    {
        for word in (0..=0xFFFF).step_by(7) {
            input.add(opcode, &[word], 0xFEFF);
        }
    }
    // CAS2 has a word for each address
    for registers in 0..=0x1FF {
        let word = |bits: u16| (bits & 0x1C0) | (bits & 7) | (bits & 0x38) << 9;
        input.add(0x0CFC, &[word(registers), word(!registers)], 0);
        input.add(0x0EFC, &[word(registers), 0x8000 | word(!registers)], 0);
    }
    check_all(
        &program,
        &CpuVariant::ALL[2..],
        "second-words",
        &input,
        25_000,
    );
}
