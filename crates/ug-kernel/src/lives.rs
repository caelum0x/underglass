//! Which kernel runs, where a memory holds more than one. A virtual machine
//! that restarts keeps its memory, and the kernel before it stays readable
//! until the new one hands those pages out again: whole enough to be found, and
//! dead. Reading it would tell what the machine did before, as if it were now.

use crate::error::KernelError;
use crate::identity::uptime_of;
use crate::kernel::Kernel;
use crate::log::{Log, read_log};

const PANIC: &str = "Kernel panic - not syncing:";
/// What a kernel writes as it goes down.
const LAST: [&str; 3] = [PANIC, "reboot: ", "sysrq: Resetting"];

/// What tells a dead kernel from a running one.
pub(crate) struct Life {
    /// Its log says it went down, or has lost the text of its own lines.
    ended: bool,
    uptime_seconds: Option<u64>,
    pub(crate) panic: Option<String>,
}

impl Life {
    pub(crate) fn of(kernel: &Kernel) -> Self {
        let log = read_log(kernel).ok();
        Self {
            ended: log.as_ref().is_some_and(ended),
            uptime_seconds: uptime_of(kernel).ok().flatten(),
            panic: log.as_ref().and_then(panic_in),
        }
    }
}

/// Only the kernel's own records (facility 0) count: a program cannot fake one
/// through `/dev/kmsg`.
fn ended(log: &Log) -> bool {
    // Zeros where the text was: those pages were taken back and handed out
    // again, which does not happen under a kernel that runs.
    log.records.iter().any(|r| {
        r.facility == 0
            && (r.text.starts_with('\0') || LAST.iter().any(|last| r.text.starts_with(last)))
    })
}

fn panic_in(log: &Log) -> Option<String> {
    log.records
        .iter()
        .filter(|r| r.facility == 0)
        .find_map(|r| r.text.strip_prefix(PANIC))
        .map(|why| why.trim().chars().take(200).collect())
}

/// Why the kernel says it panicked. A log that cannot be read says nothing.
pub fn last_words(kernel: &Kernel) -> Result<Option<String>, KernelError> {
    Ok(panic_in(&read_log(kernel)?))
}

/// The one that runs: not one that says it went down, and of the others the
/// youngest, since a restart is what leaves a second kernel behind.
pub(crate) fn running(lives: &[Life]) -> usize {
    (0..lives.len())
        .min_by_key(|at| {
            let life = &lives[*at];
            (
                life.ended,
                life.uptime_seconds.is_none(),
                life.uptime_seconds,
            )
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{Life, ended, panic_in, running};
    use crate::log::{Log, Record};

    fn life(ended: bool, uptime_seconds: Option<u64>) -> Life {
        Life {
            ended,
            uptime_seconds,
            panic: None,
        }
    }

    fn log(facility: u8, text: &str) -> Log {
        Log {
            records: vec![Record {
                seq: 0,
                time_ns: 0,
                level: 0,
                facility,
                text: text.to_owned(),
            }],
            skipped: 0,
        }
    }

    #[test]
    fn the_dead_kernel_is_not_taken_for_the_running_one() {
        assert_eq!(running(&[life(true, Some(6)), life(false, Some(900))]), 1);
        // Its last lines already overwritten: the younger one started later.
        assert_eq!(running(&[life(false, Some(6)), life(false, Some(1))]), 1);
        assert_eq!(running(&[life(false, None), life(false, Some(1))]), 1);
    }

    #[test]
    fn a_kernel_whose_log_was_wiped_is_not_the_running_one() {
        assert!(ended(&log(0, "\0\0\0\0")));
        assert!(!ended(&log(1, "\0\0\0\0")));
    }

    #[test]
    fn a_program_cannot_say_the_kernel_panicked() {
        let faked = log(1, "Kernel panic - not syncing: made up");
        assert!(!ended(&faked) && panic_in(&faked).is_none());
        let real = log(0, "Kernel panic - not syncing: sysrq triggered crash");
        assert!(ended(&real));
        assert_eq!(panic_in(&real).as_deref(), Some("sysrq triggered crash"));
    }
}
