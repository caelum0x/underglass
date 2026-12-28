//! Many machines made from one, and the one among them that is not like the
//! others. Forks of a point run the same programs from the same memory; what
//! only one of them runs, listens on, talks to, loaded or keeps is the news.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::{PAGE, RunSet};

use crate::census::{Category, Census};
use crate::report::size;
use crate::state::State;

/// Memory of one kind this much over the fleet's middle is worth a sentence.
const MEMORY_MARGIN: u64 = 4 << 20;
/// Bytes of each machine compared at a time.
const AT_ONCE: u64 = 1 << 20;
/// Differences named for one machine in its sentences.
const NAMED: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Aspect {
    Program,
    Executable,
    Listening,
    Connection,
    Module,
    Bpf,
    WritableFile,
}

impl Aspect {
    fn weight(self) -> f64 {
        match self {
            Aspect::Module | Aspect::Bpf => 5.0,
            Aspect::Listening | Aspect::Connection | Aspect::Executable => 4.0,
            Aspect::Program => 3.0,
            Aspect::WritableFile => 2.0,
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Aspect::Program => "runs",
            Aspect::Executable => "runs a program from",
            Aspect::Listening => "listens:",
            Aspect::Connection => "talks:",
            Aspect::Module => "has loaded the module",
            Aspect::Bpf => "has loaded the BPF program",
            Aspect::WritableFile => "keeps",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Difference {
    pub aspect: Aspect,
    pub what: String,
    /// Machines of the fleet that have it, this one counted if it does.
    pub holders: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub name: String,
    pub score: f64,
    /// Has it, though most do not.
    pub only: Vec<Difference>,
    /// Lacks it, though most have it.
    pub lacks: Vec<Difference>,
    pub held: BTreeMap<Category, u64>,
    /// Bytes of its memory that differ from what most of the fleet holds in
    /// the same place; for running forks, the bytes it wrote itself.
    pub own_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fleet {
    pub answer: Vec<String>,
    pub members: Vec<Member>,
    /// Features every machine shares.
    pub shared: usize,
}

/// The places a program can write to without a disk, where what was brought in
/// after the point is found.
fn writable(path: &str) -> bool {
    ["/tmp/", "/dev/shm/", "/run/", "/var/tmp/", "shared memory "]
        .iter()
        .any(|start| path.starts_with(start))
}

/// A command line without the parts that differ between forks by nature.
fn steady_words(line: &str) -> String {
    line.chars().take(120).collect()
}

fn features(state: &State) -> BTreeSet<(Aspect, String)> {
    let mut found = BTreeSet::new();
    for program in &state.programs {
        let line = match program.command_line.is_empty() {
            true => program.command.clone(),
            false => steady_words(&program.command_line),
        };
        let line = match program.uid {
            0 => line,
            uid => format!("{line} (as user {uid})"),
        };
        found.insert((Aspect::Program, line));
        if !program.executable.is_empty() {
            found.insert((Aspect::Executable, program.executable.clone()));
        }
    }
    for end in &state.endpoints {
        if end.state == "listen" {
            found.insert((
                Aspect::Listening,
                format!("{} on {}", end.command, end.local),
            ));
        } else if !end.remote.is_empty() && end.family != "unix" {
            // The port a program dials out from is a new one each time.
            let to = format!("{} to {}", end.command, end.remote);
            found.insert((Aspect::Connection, to));
        }
    }
    found.extend(state.modules.iter().map(|m| (Aspect::Module, m.clone())));
    found.extend(state.bpf.iter().map(|b| (Aspect::Bpf, b.clone())));
    found.extend(
        state
            .cached
            .keys()
            .filter(|path| writable(path))
            .map(|path| (Aspect::WritableFile, path.clone())),
    );
    found
}

fn middle(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

/// For each machine, the bytes of pages whose contents most machines do not
/// share. Pages are compared by a 64-bit mix of their words: enough to tell
/// them apart, nothing an attacker is kept from.
fn unlike(kernels: &[Kernel]) -> Result<Vec<u64>, KernelError> {
    let size = kernels.iter().map(|k| k.memory().size()).max().unwrap_or(0);
    let mut own = vec![0; kernels.len()];
    let mut chunks = vec![vec![0; AT_ONCE as usize]; kernels.len()];
    let mut prints = vec![0u64; kernels.len()];
    let mut at = 0;
    while at < size {
        for (kernel, chunk) in kernels.iter().zip(&mut chunks) {
            chunk.fill(0);
            let memory = kernel.memory();
            let held = memory.size().saturating_sub(at).min(AT_ONCE) as usize;
            match memory.read(at, &mut chunk[..held]) {
                Ok(()) | Err(ug_mem::MemError::OutOfRange { .. }) => {}
                Err(other) => return Err(other.into()),
            }
        }
        for start in (0..AT_ONCE as usize).step_by(PAGE as usize) {
            for (chunk, print) in chunks.iter().zip(&mut prints) {
                *print = mix(&chunk[start..start + PAGE as usize]);
            }
            let common = prints
                .iter()
                .map(|p| (prints.iter().filter(|q| *q == p).count(), *p))
                .max()
                .unwrap_or_default();
            for (bytes, print) in own.iter_mut().zip(&prints) {
                if *print != common.1 || common.0 < 2 {
                    *bytes += PAGE;
                }
            }
        }
        at += AT_ONCE;
    }
    Ok(own)
}

fn mix(page: &[u8]) -> u64 {
    page.as_chunks::<8>()
        .0
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |mix, word| {
            (mix ^ u64::from_le_bytes(*word))
                .wrapping_mul(0x100_0000_01b3)
                .rotate_left(23)
        })
}

/// `machines`: a name, its kernel, and whether it is running. A dump has no
/// layers, so its own pages are those unlike the others'.
pub fn compare(machines: &[(String, Kernel, bool)]) -> Result<Fleet, KernelError> {
    let mut states = Vec::new();
    for (_, kernel, _) in machines {
        states.push(State::read(kernel, &Census::take(kernel)?)?);
    }
    let own = if machines.iter().all(|(_, _, live)| *live) {
        machines
            .iter()
            .map(|(_, kernel, _)| Ok(RunSet::new(kernel.memory().written()?).bytes()))
            .collect::<Result<Vec<_>, KernelError>>()?
    } else {
        unlike(&machines.iter().map(|m| m.1.clone()).collect::<Vec<_>>())?
    };

    let all: Vec<BTreeSet<(Aspect, String)>> = states.iter().map(features).collect();
    let mut holders: BTreeMap<&(Aspect, String), usize> = BTreeMap::new();
    for set in &all {
        for feature in set {
            *holders.entry(feature).or_default() += 1;
        }
    }
    let count = machines.len();
    let difference = |feature: &(Aspect, String), holders: usize| Difference {
        aspect: feature.0,
        what: feature.1.clone(),
        holders,
    };
    let kinds = [Category::Process, Category::FileCache, Category::Slab];
    let middles: Vec<u64> = kinds
        .iter()
        .map(|kind| {
            middle(
                states
                    .iter()
                    .map(|s| s.held.get(kind).copied().unwrap_or(0))
                    .collect(),
            )
        })
        .collect();

    let mut members = Vec::new();
    for (at, ((name, _, _), set)) in machines.iter().zip(&all).enumerate() {
        let mut only: Vec<Difference> = set
            .iter()
            .filter_map(|f| {
                let held = holders.get(f).copied().unwrap_or(0);
                // A minority: fewer than half of the fleet.
                (held * 2 < count).then(|| difference(f, held))
            })
            .collect();
        let mut lacks: Vec<Difference> = holders
            .iter()
            .filter(|(f, held)| **held * 2 > count && !set.contains(**f))
            .map(|(f, held)| difference(f, *held))
            .collect();
        let rare = |d: &Difference| d.aspect.weight() * (1.0 - d.holders as f64 / count as f64);
        only.sort_by(|a, b| rare(b).total_cmp(&rare(a)));
        lacks.sort_by(|a, b| b.aspect.weight().total_cmp(&a.aspect.weight()));
        let mut score = only.iter().map(rare).sum::<f64>()
            + lacks.iter().map(|d| d.aspect.weight() / 2.0).sum::<f64>()
            // An empty sum is -0.0.
            + 0.0;
        for (kind, middle) in kinds.iter().zip(&middles) {
            let held = states[at].held.get(kind).copied().unwrap_or(0);
            if held > middle + MEMORY_MARGIN {
                score += ((held - middle) as f64 / f64::from(1 << 20)).log2();
            }
        }
        members.push(Member {
            name: name.clone(),
            score,
            only,
            lacks,
            held: states[at].held.clone(),
            own_bytes: own[at],
        });
    }
    let shared = holders.values().filter(|held| **held == count).count();
    let answer = sentences(&members, &kinds, &middles);
    members.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(Fleet {
        answer,
        members,
        shared,
    })
}

fn sentences(members: &[Member], kinds: &[Category], middles: &[u64]) -> Vec<String> {
    let mut ranked: Vec<&Member> = members.iter().collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let Some(first) = ranked.first() else {
        return Vec::new();
    };
    let next = ranked.get(1).map_or(0.0, |m| m.score);
    if first.score <= 0.0 {
        return vec![format!(
            "All {} machines run, listen on and keep the same things.",
            members.len()
        )];
    }
    let mut said = Vec::new();
    if first.score < next * 1.5 {
        said.push("More than one machine differs from the rest:".to_owned());
        for member in ranked.iter().filter(|m| m.score * 1.5 >= first.score) {
            said.push(format!(
                "  {}: {} differences",
                member.name,
                member.only.len() + member.lacks.len()
            ));
        }
        return said;
    }
    said.push(format!(
        "{} is not like the other {}.",
        first.name,
        members.len() - 1
    ));
    for d in first.only.iter().take(NAMED) {
        let who = match d.holders {
            1 => "It alone".to_owned(),
            n => format!("It and {} more", n - 1),
        };
        said.push(format!("{who} {} {}", d.aspect.verb(), d.what));
    }
    for d in first.lacks.iter().take(NAMED) {
        said.push(format!(
            "It does not have what {} others have: {} {}",
            d.holders,
            d.aspect.verb().trim_end_matches(':'),
            d.what
        ));
    }
    for (kind, middle) in kinds.iter().zip(middles) {
        let held = first.held.get(kind).copied().unwrap_or(0);
        if held > middle + MEMORY_MARGIN {
            said.push(format!(
                "Its {} take {}, where the middle of the fleet takes {}.",
                kind.title(),
                size(held),
                size(*middle)
            ));
        }
    }
    said
}
