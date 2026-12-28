//! Two states of one machine's memory, and what happened between them: every
//! page that differs, put to its owner, and every program, socket, file and
//! kernel message that came or went.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::{GuestPhys, PAGE};

use crate::census::{Category, Census};
use crate::report::{Report, size};
use crate::state::{Endpoint, Program, State};

/// Bytes of both memories compared at a time.
const AT_ONCE: u64 = 1 << 20;
/// Named in one sentence.
const NAMED: usize = 3;

#[derive(Debug, Clone, Serialize)]
pub struct File {
    pub path: String,
    pub before: u64,
    pub after: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Said {
    pub seconds: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Difference {
    /// What the machine did between the two, in sentences.
    pub answer: Vec<String>,
    pub seconds_between: Option<u64>,
    /// The second state is of a kernel that started after the first.
    pub restarted: bool,
    pub changed_bytes: u64,
    /// The changed pages, by what holds them now.
    pub now: Report,
    /// Of the changed pages that are free now: what held them before.
    pub freed: Report,
    pub started: Vec<Program>,
    pub ended: Vec<Program>,
    pub opened: Vec<Endpoint>,
    pub closed: Vec<Endpoint>,
    pub files: Vec<File>,
    pub modules_loaded: Vec<String>,
    pub modules_gone: Vec<String>,
    pub bpf_loaded: Vec<String>,
    pub bpf_gone: Vec<String>,
    pub log: Vec<Said>,
}

/// The frames whose bytes are not the same in both.
pub fn changed(before: &dyn GuestPhys, after: &dyn GuestPhys) -> Result<Vec<usize>, KernelError> {
    let size = before.size().max(after.size());
    let mut found = Vec::new();
    let (mut old, mut new) = (vec![0; AT_ONCE as usize], vec![0; AT_ONCE as usize]);
    let read = |memory: &dyn GuestPhys, at: u64, into: &mut [u8]| {
        into.fill(0);
        let held = memory.size().saturating_sub(at).min(into.len() as u64) as usize;
        match memory.read(at, &mut into[..held]) {
            // A hole in a large machine's memory reads as nothing.
            Ok(()) | Err(ug_mem::MemError::OutOfRange { .. }) => Ok(()),
            Err(other) => Err(other),
        }
    };
    let mut at = 0;
    while at < size {
        read(before, at, &mut old)?;
        read(after, at, &mut new)?;
        let pages = old
            .chunks(PAGE as usize)
            .zip(new.chunks(PAGE as usize))
            .enumerate();
        found.extend(
            pages
                .filter(|(_, (a, b))| a != b)
                .map(|(page, _)| (at / PAGE) as usize + page),
        );
        at += AT_ONCE;
    }
    Ok(found)
}

fn named<T>(all: &[T], one: impl Fn(&T) -> String) -> String {
    let mut names: Vec<String> = all.iter().take(NAMED).map(one).collect();
    if all.len() > NAMED {
        names.push(format!("{} more", all.len() - NAMED));
    }
    names.join(", ")
}

fn missing<T: Ord + Clone>(from: &BTreeSet<T>, of: &BTreeSet<T>) -> Vec<T> {
    of.difference(from).cloned().collect()
}

fn programs(from: &[Program], of: &[Program]) -> Vec<Program> {
    let known: BTreeSet<(u32, u64)> = from.iter().map(|p| (p.pid, p.started)).collect();
    of.iter()
        .filter(|p| !known.contains(&(p.pid, p.started)))
        .cloned()
        .collect()
}

fn shown(program: &Program) -> String {
    match program.command_line.is_empty() {
        true => format!("{} ({})", program.command, program.pid),
        false => {
            let line: String = program.command_line.chars().take(60).collect();
            format!("{line} ({})", program.pid)
        }
    }
}

/// Files whose cached size changed, the largest change first.
fn files(before: &State, after: &State) -> Vec<File> {
    let paths: BTreeSet<&String> = before.cached.keys().chain(after.cached.keys()).collect();
    let mut found: Vec<File> = paths
        .into_iter()
        .map(|path| File {
            path: path.clone(),
            before: before.cached.get(path).copied().unwrap_or(0),
            after: after.cached.get(path).copied().unwrap_or(0),
        })
        .filter(|f| f.before != f.after)
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.before.abs_diff(f.after)));
    found
}

fn answer(d: &Difference) -> Vec<String> {
    let mut said = Vec::new();
    if d.restarted {
        said.push(
            "The machine restarted in between: the second state is of a new kernel.".to_owned(),
        );
    }
    let between = match d.seconds_between {
        Some(seconds) if !d.restarted => format!("In {seconds} s "),
        _ => "Between the two ".to_owned(),
    };
    said.push(format!(
        "{between}{} of memory changed.",
        size(d.changed_bytes)
    ));
    let mut owners: Vec<(u64, String)> = d
        .now
        .kinds
        .iter()
        // The kernel's bookkeeping of pages changes with any of them: it says nothing.
        .filter(|sum| {
            !matches!(
                sum.category,
                Category::Free | Category::PageArray | Category::Reserved
            )
        })
        .flat_map(|sum| sum.owners.iter().map(|l| (l.bytes, l.owner.shown())))
        .collect();
    owners.sort_by(|a, b| b.cmp(a));
    owners.truncate(NAMED);
    if !owners.is_empty() {
        said.push(format!(
            "Most of it now holds {}.",
            named(&owners, |(bytes, name)| format!(
                "{name} ({})",
                size(*bytes)
            ))
        ));
    }
    if !d.started.is_empty() {
        said.push(format!("Started: {}.", named(&d.started, shown)));
    }
    if !d.ended.is_empty() {
        said.push(format!("Ended: {}.", named(&d.ended, shown)));
    }
    let listens: Vec<&Endpoint> = d.opened.iter().filter(|e| e.state == "listen").collect();
    if !listens.is_empty() {
        said.push(format!(
            "Newly listening: {}.",
            named(&listens, |e| format!("{} on {}", e.command, e.local))
        ));
    }
    let talks: Vec<&Endpoint> = d.opened.iter().filter(|e| !e.remote.is_empty()).collect();
    if !talks.is_empty() {
        said.push(format!(
            "New connections: {}.",
            named(&talks, |e| format!("{} to {}", e.command, e.remote))
        ));
    }
    let dropped: Vec<&File> = d.files.iter().filter(|f| f.after == 0).collect();
    if !dropped.is_empty() {
        said.push(format!(
            "No longer in memory: {}.",
            named(&dropped, |f| format!("{} ({})", f.path, size(f.before)))
        ));
    }
    for (verb, list) in [
        ("Kernel modules loaded", &d.modules_loaded),
        ("Kernel modules gone", &d.modules_gone),
        ("BPF programs loaded", &d.bpf_loaded),
        ("BPF programs gone", &d.bpf_gone),
    ] {
        if !list.is_empty() {
            said.push(format!("{verb}: {}.", named(list, String::clone)));
        }
    }
    said
}

/// Both kernels of the two memories are read, then the memories compared.
pub fn between(before: &Kernel, after: &Kernel) -> Result<Difference, KernelError> {
    let old_census = Census::take(before)?;
    let new_census = Census::take(after)?;
    let old = State::read(before, &old_census)?;
    let new = State::read(after, &new_census)?;
    let frames = changed(before.memory().as_ref(), after.memory().as_ref())?;
    let restarted = before.bases() != after.bases() || new.uptime_seconds + 1 < old.uptime_seconds;
    let is_free = |frame: &usize| {
        new_census
            .owner(*frame)
            .is_some_and(|o| o.category == Category::Free)
    };
    let freed = frames.iter().copied().filter(is_free);
    let held_before: BTreeMap<u64, &str> =
        old.log.iter().map(|r| (r.seq, r.text.as_str())).collect();
    let log = new
        .log
        .iter()
        .filter(|r| restarted || held_before.get(&r.seq) != Some(&r.text.as_str()))
        .filter(|r| {
            restarted
                || held_before
                    .keys()
                    .next_back()
                    .is_none_or(|last| r.seq > *last)
        })
        .map(|r| Said {
            seconds: r.time_ns as f64 / 1e9,
            text: r.text.clone(),
        })
        .collect();
    let mut difference = Difference {
        answer: Vec::new(),
        seconds_between: (!restarted)
            .then(|| new.uptime_seconds.saturating_sub(old.uptime_seconds)),
        restarted,
        changed_bytes: frames.len() as u64 * PAGE,
        now: Report::of(&new_census, frames.iter().copied(), 12),
        freed: Report::of(&old_census, freed, 8),
        started: programs(&old.programs, &new.programs),
        ended: programs(&new.programs, &old.programs),
        opened: missing(&old.endpoints, &new.endpoints),
        closed: missing(&new.endpoints, &old.endpoints),
        files: files(&old, &new),
        modules_loaded: missing(&old.modules, &new.modules),
        modules_gone: missing(&new.modules, &old.modules),
        bpf_loaded: missing(&old.bpf, &new.bpf),
        bpf_gone: missing(&new.bpf, &old.bpf),
        log,
    };
    difference.answer = answer(&difference);
    Ok(difference)
}
