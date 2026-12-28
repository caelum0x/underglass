//! Why a kernel died, from what it left in memory: what it said, which process
//! it was serving, the instruction it stopped at with the registers that
//! instruction used, each of them named, and who held the memory at that
//! moment. The dead kernel is still whole; nothing has to have been configured
//! before it died.

use std::collections::BTreeMap;

use iced_x86::{
    Decoder, DecoderOptions, Formatter, Instruction, IntelFormatter, Mnemonic, OpKind, Register,
};
use serde::Serialize;
use ug_kernel::{Kernel, KernelError, read_log};
use ug_objects::detail;
use ug_objects::task;

use crate::address::Reader;
use crate::census::Category;
use crate::report::{Report, size};

/// Instructions shown before the one that faulted.
const BEFORE: usize = 6;
/// No function is longer.
const LONGEST: u64 = 64 << 10;
/// Parents followed from the process that was running.
const GENERATIONS: usize = 12;
const LAST_LINES: usize = 12;

const REGISTERS: [&str; 17] = [
    "RIP", "RSP", "RAX", "RBX", "RCX", "RDX", "RSI", "RDI", "RBP", "R08", "R09", "R10", "R11",
    "R12", "R13", "R14", "R15",
];

/// What the kernel's report of its own death holds.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Oops {
    /// The sentence after `Kernel panic - not syncing:`.
    pub panic: Option<String>,
    /// The first line of the fault, such as `BUG: kernel NULL pointer…`.
    pub fault: Option<String>,
    pub pid: Option<u32>,
    pub command: Option<String>,
    /// `function+0x1a` of the kernel instruction it stopped at.
    pub stopped_at: Option<String>,
    pub registers: BTreeMap<String, u64>,
    /// The address the processor could not use.
    pub faulting_address: Option<u64>,
    /// The functions of the trace, the unreliable ones left out.
    pub trace: Vec<String>,
}

/// `func+0x1a/0x20 [module]` without the length: `func+0x1a`.
fn place(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?;
    let (name, _) = first.split_once('/').unwrap_or((first, ""));
    name.contains("+0x").then(|| name.to_owned())
}

/// The fault's own lines among the console's or the log's.
pub fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Oops {
    let mut oops = Oops::default();
    let mut in_trace = false;
    for line in lines {
        // A console line may carry its time in brackets.
        let line = match line.split_once("] ") {
            Some((stamp, rest)) if stamp.starts_with('[') => rest,
            _ => line,
        };
        let text = line.trim();
        if let Some(why) = text.strip_prefix("Kernel panic - not syncing:") {
            oops.panic = Some(why.trim().to_owned());
        }
        let fault = [
            "BUG:",
            "general protection fault",
            "Unable to handle",
            "kernel BUG at",
        ]
        .iter()
        .any(|start| text.starts_with(start));
        if fault && oops.fault.is_none() {
            oops.fault = Some(text.to_owned());
        }
        if let Some((_, rest)) = text.split_once("PID: ")
            && text.starts_with("CPU:")
            && oops.pid.is_none()
        {
            let mut words = rest.split_whitespace();
            oops.pid = words.next().and_then(|w| w.parse().ok());
            if words.next() == Some("Comm:") {
                oops.command = words.next().map(str::to_owned);
            }
        }
        // `0010` is the kernel's code segment: a program's own RIP is not it.
        if let Some(rest) = text.strip_prefix("RIP: 0010:")
            && oops.stopped_at.is_none()
        {
            oops.stopped_at = place(rest);
        }
        let mut words = text.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let Some(name) = word.strip_suffix(':') else {
                continue;
            };
            let value = words.peek().and_then(|v| {
                let v = v.rsplit(':').next()?;
                (v.len() == 16).then(|| u64::from_str_radix(v, 16).ok())?
            });
            match value {
                Some(value) if name == "CR2" => oops.faulting_address = Some(value),
                // The registers of the first report are the fault's.
                Some(value) if REGISTERS.contains(&name) => {
                    oops.registers.entry(name.to_owned()).or_insert(value);
                }
                _ => {}
            }
        }
        if text.starts_with("Call Trace:") {
            in_trace = oops.trace.is_empty();
        } else if in_trace {
            if text.starts_with("</TASK>") || text.starts_with("RIP:") || text.is_empty() {
                in_trace = false;
            } else if !text.starts_with('?') {
                oops.trace.extend(place(text));
            }
        }
    }
    oops
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub address: u64,
    pub text: String,
    pub faulted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Named {
    pub register: String,
    pub value: u64,
    pub what: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Crash {
    pub answer: Vec<String>,
    pub oops: Oops,
    /// The instructions up to the one it stopped at.
    pub instructions: Vec<Line>,
    pub registers: Vec<Named>,
    /// The process and its parents, the process first.
    pub ancestry: Vec<String>,
    pub memory: Report,
    pub last_lines: Vec<String>,
}

fn register_of(oops: &Oops, register: Register) -> Option<u64> {
    let full = register.full_register();
    let name = format!("{full:?}");
    let name = match name.as_str() {
        "R8" => "R08".to_owned(),
        "R9" => "R09".to_owned(),
        _ => name,
    };
    oops.registers.get(&name).copied()
}

/// The address a memory operand named, computed from the registers reported.
fn effective(oops: &Oops, instruction: &Instruction) -> Option<(u64, String)> {
    let has_memory =
        (0..instruction.op_count()).any(|at| instruction.op_kind(at) == OpKind::Memory);
    // `lea` computes an address and touches nothing.
    if !has_memory || instruction.mnemonic() == Mnemonic::Lea {
        return None;
    }
    if instruction.is_ip_rel_memory_operand() {
        let address = instruction.ip_rel_memory_address();
        return Some((address, "a fixed address of the image".into()));
    }
    let mut address = instruction.memory_displacement64();
    let mut parts = Vec::new();
    let base = instruction.memory_base();
    if base != Register::None {
        let value = register_of(oops, base)?;
        address = address.wrapping_add(value);
        parts.push(format!("{base:?} = {value:#x}").to_lowercase());
    }
    let index = instruction.memory_index();
    if index != Register::None {
        let value = register_of(oops, index)?;
        let scale = u64::from(instruction.memory_index_scale());
        address = address.wrapping_add(value.wrapping_mul(scale));
        parts.push(format!("{index:?} = {value:#x}, times {scale}").to_lowercase());
    }
    let displacement = instruction.memory_displacement64();
    if displacement != 0 && !parts.is_empty() {
        parts.push(format!("plus {displacement:#x}"));
    }
    Some((address, parts.join(", ")))
}

/// The function's instructions from its first byte, so that each begins where
/// the processor began it, up to the one at `at`.
fn decode(kernel: &Kernel, start: u64, at: u64) -> Result<Vec<Instruction>, KernelError> {
    let length = at.saturating_sub(start).min(LONGEST) + 15;
    let code = kernel.bytes(start, length as usize)?;
    let mut decoder = Decoder::with_ip(64, &code, start, DecoderOptions::NONE);
    let mut found = Vec::new();
    while decoder.can_decode() && decoder.ip() <= at {
        found.push(decoder.decode());
    }
    Ok(found)
}

/// `function+0x1a` as a running address.
fn resolve(kernel: &Kernel, place: &str) -> Option<(u64, u64)> {
    let (name, into) = place.split_once("+0x")?;
    let start = kernel.symbol(name).ok()?;
    Some((
        start,
        start.wrapping_add(u64::from_str_radix(into, 16).ok()?),
    ))
}

fn instructions(reader: &Reader<'_>, oops: &Oops) -> Vec<(Line, Instruction)> {
    let kernel = reader.kernel();
    let found = oops
        .stopped_at
        .as_deref()
        .and_then(|place| resolve(kernel, place))
        .and_then(|(start, at)| Some((decode(kernel, start, at).ok()?, at)));
    let Some((all, at)) = found else {
        return Vec::new();
    };
    let mut formatter = IntelFormatter::new();
    let skip = all.len().saturating_sub(BEFORE + 1);
    all.into_iter()
        .skip(skip)
        .map(|instruction| {
            let mut text = String::new();
            formatter.format(&instruction, &mut text);
            // Where a call or a jump goes is a number until it is named.
            if instruction.near_branch_target() != 0
                && let Some(name) = reader.symbol(instruction.near_branch_target())
            {
                text = format!("{text}  ; {}", name.trim_end_matches("+0x0"));
            }
            let line = Line {
                address: instruction.ip(),
                text,
                faulted: instruction.ip() == at,
            };
            (line, instruction)
        })
        .collect()
}

fn ancestry(kernel: &Kernel, pid: u32) -> Vec<String> {
    let mut found = Vec::new();
    let mut next = Some(pid);
    while let Some(pid) = next.filter(|p| *p > 0) {
        if found.len() >= GENERATIONS {
            break;
        }
        let Ok(Some(task)) = task::find(kernel, pid) else {
            break;
        };
        let line = detail::detail(kernel, task.process.address)
            .ok()
            .and_then(|d| d.command_line)
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| task.process.command.clone());
        let line: String = line.chars().take(120).collect();
        found.push(format!("{} ({pid})", line.trim_end()));
        next = (task.process.parent != pid).then_some(task.process.parent);
    }
    found
}

/// What the faulting access means, in a sentence.
fn meaning(reader: &Reader<'_>, oops: &Oops, instruction: &Instruction) -> Option<String> {
    let (address, how) = effective(oops, instruction)?;
    let what = match address {
        a if a < 4096 => format!(
            "offset {a:#x} from a null pointer: the structure was never there, and its field at {a:#x} was asked for"
        ),
        a => reader.kernel_address(a).what,
    };
    let how = if how.is_empty() {
        String::new()
    } else {
        format!(" ({how})")
    };
    Some(format!(
        "That instruction used memory at {address:#x}{how}: {what}."
    ))
}

fn answer(reader: &Reader<'_>, crash: &Crash, faulted: Option<&Instruction>) -> Vec<String> {
    let oops = &crash.oops;
    let mut said = Vec::new();
    match (&oops.panic, &oops.fault) {
        (None, None) => {
            said.push("This kernel has not reported a panic or a fault: it is not dead.".into());
            return said;
        }
        (Some(why), _) => said.push(format!(
            "The kernel panicked: {}.",
            why.trim_end_matches('.')
        )),
        (None, Some(_)) => said.push("The kernel faulted and went on.".into()),
    }
    if let Some(fault) = &oops.fault {
        said.push(format!("The fault: {fault}."));
    }
    if let Some(first) = crash.ancestry.first() {
        let parents = crash.ancestry[1..].join(", started by ");
        said.push(match parents.is_empty() {
            true => format!("It was running {first}."),
            false => format!("It was running {first}, started by {parents}."),
        });
    }
    if let Some(place) = &oops.stopped_at {
        said.push(format!("It stopped in {place}."));
    }
    if let Some(sentence) = faulted.and_then(|i| meaning(reader, oops, i)) {
        said.push(sentence);
    }
    let memory = &crash.memory;
    let part = |category| {
        let bytes = memory.held_by(category);
        (bytes, 100 * bytes / memory.bytes.max(1))
    };
    let (free, free_part) = part(Category::Free);
    // A machine that died for want of memory is explained by who had it.
    let starved = oops
        .panic
        .as_deref()
        .is_some_and(|w| w.contains("memory") || w.contains("OOM"));
    if starved || free_part < 10 {
        let (programs, programs_part) = part(Category::Process);
        let (files, files_part) = part(Category::FileCache);
        said.push(format!(
            "At that moment {} was free ({free_part} %). Programs held {} ({programs_part} %), cached and in-memory files {} ({files_part} %).",
            size(free),
            size(programs),
            size(files)
        ));
        let largest: Vec<String> = memory
            .kinds
            .iter()
            .filter(|s| matches!(s.category, Category::Process | Category::FileCache))
            .flat_map(|s| s.owners.iter())
            .map(|l| (l.bytes, l.owner.shown()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .rev()
            .take(3)
            .map(|(bytes, name)| format!("{name} {}", size(bytes)))
            .collect();
        if !largest.is_empty() {
            said.push(format!("The largest holders: {}.", largest.join(", ")));
        }
    }
    said
}

/// `report` is the fault's text from elsewhere, for a kernel whose log no
/// longer holds it; without it the kernel's own log is read.
pub fn explain(reader: &Reader<'_>, report: Option<&str>) -> Result<Crash, KernelError> {
    let kernel = reader.kernel();
    let log = read_log(kernel)?;
    let own: Vec<&str> = log
        .records
        .iter()
        // Only the kernel's own records: a program can write anything else.
        .filter(|r| r.facility == 0)
        .flat_map(|r| r.text.lines())
        .collect();
    let oops = match report {
        Some(text) => parse(text.lines()),
        None => parse(own.iter().copied()),
    };
    let decoded = instructions(reader, &oops);
    let faulted = decoded
        .iter()
        .find(|(line, _)| line.faulted)
        .map(|(_, i)| *i);
    let registers = oops
        .registers
        .iter()
        .filter(|(_, value)| ug_objects::steady::kernel_pointer(**value))
        .filter_map(|(register, value)| {
            let at = reader.kernel_address(*value);
            at.physical.map(|_| Named {
                register: register.clone(),
                value: *value,
                what: at.what,
            })
        })
        .collect();
    let census = reader.census();
    let mut crash = Crash {
        answer: Vec::new(),
        instructions: decoded.iter().map(|(line, _)| line.clone()).collect(),
        registers,
        ancestry: oops
            .pid
            .map(|pid| ancestry(kernel, pid))
            .unwrap_or_default(),
        memory: Report::of(census, 0..census.frames_total(), 8),
        last_lines: own
            .iter()
            .take_while(|l| !l.starts_with("Kernel panic"))
            .map(|l| (*l).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .take(LAST_LINES)
            .rev()
            .collect(),
        oops,
    };
    crash.answer = answer(reader, &crash, faulted.as_ref());
    Ok(crash)
}
