//! What a check reports, and the rule that a finding must be seen twice.

use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::error::KernelError;
use crate::kernel::Kernel;

/// A running machine changes under the reader: between two looks.
const BETWEEN: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    HiddenProcess,
    HiddenModule,
    PatchedCode,
    HookedTable,
    UnownedCode,
    Secret,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub kind: Kind,
    /// What it is about: a process, a module, a function, a table.
    pub subject: String,
    /// One sentence a person can act on.
    pub detail: String,
    /// The running address it was found at.
    pub address: Option<u64>,
    pub pid: Option<u32>,
    /// For what one view shows and another does not.
    pub seen_in: Vec<String>,
    pub missing_from: Vec<String>,
}

impl Finding {
    pub fn new(kind: Kind, subject: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            kind,
            subject: subject.into(),
            detail: detail.into(),
            address: None,
            pid: None,
            seen_in: Vec::new(),
            missing_from: Vec::new(),
        }
    }

    /// Whether two looks saw the same thing.
    pub fn same(&self, other: &Finding) -> bool {
        self.kind == other.kind && self.subject == other.subject && self.pid == other.pid
    }
}

pub trait Check: Send + Sync {
    fn name(&self) -> &'static str;
    fn run(&self, kernel: &Kernel) -> Result<Vec<Finding>, KernelError>;
}

/// The findings of `check` that are still there on a second, fresh look.
pub fn confirmed(kernel: &Kernel, check: &dyn Check) -> Result<Vec<Finding>, KernelError> {
    let first = check.run(kernel)?;
    if first.is_empty() {
        return Ok(first);
    }
    thread::sleep(BETWEEN);
    kernel.refresh()?;
    let second = check.run(kernel)?;
    Ok(second
        .into_iter()
        .filter(|finding| first.iter().any(|earlier| earlier.same(finding)))
        .collect())
}
