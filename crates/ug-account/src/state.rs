//! What a machine is at one moment, as far as two moments or two machines can
//! be told apart by: its programs, what they listen on and talk to, what the
//! kernel has loaded, and what its memory holds.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use ug_kernel::{Kernel, KernelError, Record, identity, read_log};
use ug_objects::bpf;
use ug_objects::detail::{self, OpenFile};
use ug_objects::module::{self, ModuleView};
use ug_objects::task::{self, TaskView};

use crate::census::{Category, Census};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Program {
    pub pid: u32,
    /// Nanoseconds after boot: with the pid, the one process it is.
    pub started: u64,
    pub command: String,
    pub uid: u32,
    pub command_line: String,
    pub executable: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Endpoint {
    pub command: String,
    pub pid: u32,
    pub family: String,
    pub kind: String,
    pub state: String,
    pub local: String,
    pub remote: String,
}

impl Endpoint {
    pub fn shown(&self) -> String {
        match (self.remote.is_empty(), self.state.as_str()) {
            (true, "listen") => format!("listens on {}", self.local),
            (true, _) => format!("holds {} {}", self.family, self.local),
            _ => format!("talks to {} from {}", self.remote, self.local),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct State {
    pub hostname: String,
    pub uptime_seconds: u64,
    pub programs: Vec<Program>,
    pub kernel_threads: usize,
    pub endpoints: BTreeSet<Endpoint>,
    pub modules: BTreeSet<String>,
    pub bpf: BTreeSet<String>,
    /// Bytes of each file that are in memory.
    pub cached: BTreeMap<String, u64>,
    /// Bytes held by each kind.
    pub held: BTreeMap<Category, u64>,
    #[serde(skip)]
    pub log: Vec<Record>,
}

fn endpoint(command: &str, pid: u32, file: OpenFile) -> Option<Endpoint> {
    let socket = file.socket?;
    // Sockets with no address say nothing that tells machines apart.
    let local = socket.local?;
    Some(Endpoint {
        command: command.to_owned(),
        pid,
        family: socket.family,
        kind: socket.kind.to_owned(),
        state: socket.state.unwrap_or("").to_owned(),
        local,
        remote: socket.remote.unwrap_or_default(),
    })
}

impl State {
    pub fn read(kernel: &Kernel, census: &Census) -> Result<Self, KernelError> {
        let who = identity(kernel)?;
        let mut programs = Vec::new();
        let mut endpoints = BTreeSet::new();
        let mut kernel_threads = 0;
        for task in task::tasks(kernel, TaskView::TaskList)? {
            if task.process.pid != task.process.tgid {
                continue;
            }
            if task.process.kernel_thread {
                kernel_threads += 1;
                continue;
            }
            let at = task.process.address;
            let detail = detail::detail(kernel, at).ok();
            let said = |of: fn(&detail::Detail) -> &Option<String>| {
                detail
                    .as_ref()
                    .and_then(|d| of(d).clone())
                    .unwrap_or_default()
            };
            programs.push(Program {
                pid: task.process.pid,
                started: task.started,
                command: task.process.command.clone(),
                uid: task.process.uid,
                command_line: said(|d| &d.command_line).trim_end().to_owned(),
                executable: said(|d| &d.executable),
            });
            for file in detail::open_files(kernel, at).unwrap_or_default() {
                endpoints.extend(endpoint(&task.process.command, task.process.pid, file));
            }
        }
        programs.sort_by_key(|p| (p.pid, p.started));
        let modules = module::modules(kernel, ModuleView::List)?
            .into_iter()
            .map(|m| m.name)
            .collect();
        let bpf = bpf::programs(kernel)
            .unwrap_or_default()
            .into_iter()
            .map(|p| format!("{} {} {}", p.kind, p.name, p.tag))
            .collect();
        let mut cached: BTreeMap<String, u64> = BTreeMap::new();
        let mut held: BTreeMap<Category, u64> = BTreeMap::new();
        for frame in 0..census.frames_total() {
            let Some(owner) = census.owner(frame) else {
                continue;
            };
            *held.entry(owner.category).or_default() += ug_mem::PAGE;
            if owner.category == Category::FileCache {
                *cached.entry(owner.name.clone()).or_default() += ug_mem::PAGE;
            }
        }
        Ok(Self {
            hostname: who.hostname,
            uptime_seconds: who.uptime_seconds.unwrap_or(0),
            programs,
            kernel_threads,
            endpoints,
            modules,
            bpf,
            cached,
            held,
            log: read_log(kernel).map(|log| log.records).unwrap_or_default(),
        })
    }
}
