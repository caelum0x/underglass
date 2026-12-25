//! What one scan of one machine gave, in a form that is kept, sent and printed.

use serde::{Deserialize, Serialize};
use ug_kernel::{Finding, Identity};

use crate::notice::Notice;

/// A finding with the check that made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingRecord {
    pub check: String,
    pub kind: String,
    pub subject: String,
    pub detail: String,
    pub address: Option<u64>,
    pub pid: Option<u32>,
    pub seen_in: Vec<String>,
    pub missing_from: Vec<String>,
}

impl FindingRecord {
    pub fn new(check: &str, finding: Finding) -> Self {
        let kind = match serde_json::to_value(finding.kind) {
            Ok(serde_json::Value::String(kind)) => kind,
            _ => format!("{:?}", finding.kind),
        };
        Self {
            check: check.to_owned(),
            kind,
            subject: finding.subject,
            detail: finding.detail,
            address: finding.address,
            pid: finding.pid,
            seen_in: finding.seen_in,
            missing_from: finding.missing_from,
        }
    }

    /// Whether two looks saw the same thing.
    pub fn same(&self, other: &Self) -> bool {
        self.check == other.check
            && self.kind == other.kind
            && self.subject == other.subject
            && self.pid == other.pid
    }
}

/// What the machine's kernel says of itself. The guest chooses these words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    pub hostname: String,
    pub release: String,
    pub processors: u32,
    pub memory_bytes: u64,
    pub uptime_s: Option<u64>,
}

impl From<Identity> for Guest {
    fn from(identity: Identity) -> Self {
        Self {
            hostname: identity.hostname,
            release: identity.release,
            processors: identity.processors,
            memory_bytes: identity.memory_bytes,
            uptime_s: identity.uptime_seconds,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckRun {
    pub name: String,
    /// Why it gave no answer. What it found before then stays open.
    pub error: Option<String>,
    pub findings: usize,
    pub millis: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanReport {
    pub at_ms: u64,
    pub millis: f64,
    pub bytes_read: u64,
    pub reads: u64,
    pub guest: Option<Guest>,
    /// Machines of one family run one boot: they are a point and its forks.
    pub family: Option<String>,
    pub checks: Vec<CheckRun>,
    pub findings: Vec<FindingRecord>,
    pub notices: Vec<Notice>,
    /// Why the machine could not be read at all.
    pub error: Option<String>,
    /// Why its log gave no answer.
    pub log_error: Option<String>,
}

impl ScanReport {
    /// A machine that could not be opened.
    pub fn unread(at_ms: u64, why: String) -> Self {
        Self {
            at_ms,
            error: Some(why),
            ..Self::default()
        }
    }

    /// Whether everything that was to be looked at was. No detection check at
    /// all is not a clean machine: nothing was checked.
    pub fn complete(&self) -> bool {
        self.error.is_none()
            && self.log_error.is_none()
            && !self.checks.is_empty()
            && self.checks.iter().all(|check| check.error.is_none())
    }

    /// The first thing that went wrong.
    pub fn trouble(&self) -> Option<String> {
        let check = self.checks.iter().find_map(|check| {
            let why = check.error.as_ref()?;
            Some(format!("{}: {why}", check.name))
        });
        let log = self
            .log_error
            .as_ref()
            .map(|why| format!("kernel log: {why}"));
        self.error.clone().or(check).or(log)
    }
}
