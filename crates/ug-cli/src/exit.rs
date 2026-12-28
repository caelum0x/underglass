//! What every command leaves behind for a script. A scan that could not look
//! at everything never exits as if the machine were clean.

use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Done, and nothing was found.
    Clean,
    Findings,
    /// Nothing found, but not everything could be looked at.
    Incomplete,
}

/// The command could not do its work. A wrong command line exits with 2.
pub const FAILED: u8 = 3;

pub const TABLE: &str = "Commands of their own programs, each with --help:
  explain  what a silent machine waits for
  memory   whose every page is; on a fork, what it wrote since it started
  diff     what happened between two states of a machine
  odd      the one machine of a fleet that is not like the others
  crash    why a kernel died, and who held the memory
  addr     what stands at an address
  ps, proc, lsmod, bpf, hidden   what runs inside

Exit codes:
  0  done, nothing found
  1  at least one finding
  2  the command line is wrong
  3  the command could not do its work
  4  nothing found, but not everything could be checked";

impl Exit {
    /// Of a look at machines: how many findings, and was anything left unseen.
    pub fn of(findings: usize, complete: bool) -> Self {
        match (findings, complete) {
            (0, true) => Self::Clean,
            (0, false) => Self::Incomplete,
            _ => Self::Findings,
        }
    }

    pub fn code(self) -> ExitCode {
        ExitCode::from(match self {
            Self::Clean => 0,
            Self::Findings => 1,
            Self::Incomplete => 4,
        })
    }
}
