//! What goes over the unix socket: one JSON object a line, each with the
//! version of this protocol. A request of another version is answered with an
//! error that says which one is spoken here.

use serde::{Deserialize, Serialize};

use crate::book::{Book, Event, Last, Machine};
use crate::family::{How, Member, may_be_of, parent};
use crate::ledger::{Noticed, Tracked};
use crate::quarantine;
use crate::report::Guest;

pub const VERSION: u32 = 1;
/// The longest line either side takes.
pub const MOST_LINE: u64 = 4 << 20;
/// The longest a request may ask the daemon to wait.
pub const MOST_WAIT_MS: u64 = 120_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Op {
    Fleet,
    Machine {
        machine: String,
    },
    /// Look now, at one machine or at all, and answer when it is done.
    Scan {
        machine: Option<String>,
        #[serde(default)]
        wait_ms: u64,
    },
    /// The events after number `since`; waits for one if there is none.
    Events {
        since: u64,
        #[serde(default)]
        wait_ms: u64,
    },
    Metrics,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    #[serde(flatten)]
    pub op: Op,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    Version,
    BadRequest,
    NoSuchMachine,
    TimedOut,
    Busy,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "reply", content = "data", rename_all = "kebab-case")]
pub enum Reply {
    Fleet(Box<Fleet>),
    Machine(Box<Detail>),
    Scanned(Vec<Detail>),
    Events {
        events: Vec<Event>,
        /// What to ask with next time.
        next: u64,
        /// Events that were dropped before they were asked for.
        missed: u64,
    },
    Metrics {
        text: String,
    },
    Error {
        code: Code,
        message: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub v: u32,
    #[serde(flatten)]
    pub body: serde_json::Value,
}

impl Response {
    pub fn of(reply: &Reply) -> Result<Self, serde_json::Error> {
        Ok(Self {
            v: VERSION,
            body: serde_json::to_value(reply)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lineage {
    pub machine: String,
    pub how: How,
}

/// One machine of the fleet in one line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub machine: String,
    pub memory: String,
    pub hostname: Option<String>,
    pub release: Option<String>,
    pub size: u64,
    pub written_pages: u64,
    /// Written since the last look.
    pub new_pages: u64,
    pub family: Option<String>,
    pub parent: Option<Lineage>,
    pub captured: bool,
    pub last: Option<Last>,
    pub findings: usize,
    pub notices: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fleet {
    pub daemon_version: String,
    pub started_ms: u64,
    pub now_ms: u64,
    pub source: String,
    pub sandbox: String,
    /// The detection checks this daemon runs.
    pub checks: Vec<String>,
    pub machines: Vec<Row>,
    /// Why the last listing gave no answer.
    pub list_error: Option<String>,
    pub next_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Detail {
    #[serde(flatten)]
    pub row: Row,
    pub guest: Option<Guest>,
    pub open: Vec<Tracked>,
    pub noticed: Vec<Noticed>,
    pub quarantine: Vec<String>,
}

fn member<'a>(key: &'a str, machine: &Machine) -> Member<'a> {
    Member {
        key,
        born_ns: machine.born_ns,
        booted_s: machine.booted_s,
        captured: machine.captured,
    }
}

fn lineage(book: &Book, key: &str, machine: &Machine) -> Option<Lineage> {
    let family = machine.family.as_ref()?;
    let members: Vec<Member<'_>> = book
        .machines
        .iter()
        .filter(|(_, m)| m.present() && m.family.as_ref() == Some(family))
        .map(|(key, m)| member(key, m))
        .collect();
    if members.len() < 2 {
        return None;
    }
    let (first, how) = parent(&members)?;
    let source = book.machines.get(first)?;
    may_be_of(&member(key, machine), &member(first, source)).then(|| Lineage {
        machine: source.machine.clone(),
        how,
    })
}

pub fn row(book: &Book, key: &str, machine: &Machine) -> Row {
    let guest = machine.guest.as_ref();
    Row {
        machine: machine.machine.clone(),
        memory: key.to_owned(),
        hostname: guest.map(|g| g.hostname.clone()),
        release: guest.map(|g| g.release.clone()),
        size: machine.size,
        written_pages: machine.written_pages,
        new_pages: machine
            .written_pages
            .saturating_sub(machine.looked.written_pages),
        family: machine.family.clone(),
        parent: lineage(book, key, machine),
        captured: machine.captured,
        last: machine.last.clone(),
        findings: machine.ledger.open().count(),
        notices: machine.ledger.notices().len(),
    }
}

pub fn detail(book: &Book, key: &str) -> Option<Detail> {
    let machine = book.machines.get(key)?;
    let open: Vec<Tracked> = machine.ledger.open().cloned().collect();
    Some(Detail {
        row: row(book, key, machine),
        guest: machine.guest.clone(),
        quarantine: if open.is_empty() {
            Vec::new()
        } else {
            quarantine::commands(&machine.machine)
        },
        open,
        noticed: machine.ledger.notices().to_vec(),
    })
}
