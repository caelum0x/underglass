//! What a machine's kernel says went wrong, read from outside. Only records the
//! kernel itself wrote are believed: a program that writes to `/dev/kmsg` is
//! marked with another facility and cannot make a notice.

use serde::{Deserialize, Serialize};
use ug_kernel::Record;

/// The longest line of the log kept with a notice.
const MOST_LINE: usize = 200;
/// The letters of the taint flags, from bit 0 (`taint_flags` in `kernel/panic.c`).
const TAINTS: &str = "PFSRMBUDAWCIOELKXTNJ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Signal {
    Panic,
    Oops,
    Lockup,
    HungTask,
    OutOfMemory,
    Warning,
    Tainted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub signal: Signal,
    /// The process, function or flags it is about.
    pub subject: String,
    pub line: String,
    /// Records of this kind and subject in the log now.
    pub count: u64,
}

impl Notice {
    pub fn same(&self, other: &Self) -> bool {
        self.signal == other.signal && self.subject == other.subject
    }
}

/// What one record means, if it means trouble.
fn read(text: &str) -> Option<(Signal, String)> {
    let after = |start: &str| text.strip_prefix(start).map(str::trim);
    if let Some(why) = after("Kernel panic - not syncing:") {
        return Some((Signal::Panic, why.to_owned()));
    }
    if let Some(rest) = after("Out of memory: Killed process ") {
        let name = rest.split_once('(').and_then(|(_, r)| r.split_once(')'));
        let name = name.map_or("a process", |(name, _)| name);
        return Some((Signal::OutOfMemory, name.to_owned()));
    }
    if let Some(rest) = after("INFO: task ").filter(|r| r.contains("blocked for more than")) {
        let name = rest.split_once(':').map_or(rest, |(name, _)| name);
        return Some((Signal::HungTask, name.to_owned()));
    }
    if text.contains("BUG: soft lockup") {
        return Some((Signal::Lockup, "soft lockup".into()));
    }
    if text.contains("hard LOCKUP") {
        return Some((Signal::Lockup, "hard lockup".into()));
    }
    let oops = [
        "Oops",
        "BUG: unable to handle",
        "BUG: kernel NULL pointer dereference",
        "kernel BUG at",
        "general protection fault",
    ];
    if let Some(kind) = oops.iter().find(|start| text.starts_with(**start)) {
        return Some((Signal::Oops, (*kind).to_owned()));
    }
    let warned = after("WARNING: ")?;
    let place = warned.split_once(" at ").map(|(_, place)| place)?;
    Some((Signal::Warning, place.to_owned()))
}

fn short(text: &str) -> String {
    text.chars().take(MOST_LINE).collect()
}

/// The notices of a log: one for each kind and subject, however often said.
pub fn from_log(records: &[Record]) -> Vec<Notice> {
    let mut notices: Vec<Notice> = Vec::new();
    for record in records.iter().filter(|record| record.facility == 0) {
        let Some((signal, subject)) = read(&record.text) else {
            continue;
        };
        let new = Notice {
            signal,
            subject: short(&subject),
            line: short(&record.text),
            count: 1,
        };
        match notices.iter_mut().find(|seen| seen.same(&new)) {
            Some(seen) => seen.count += 1,
            None => notices.push(new),
        }
    }
    notices
}

/// Bit 12, `O`: an out-of-tree module. virtax loads its own guest module in
/// every machine, so this flag is set on all of them and says nothing. A module
/// somebody else loaded is for the checks of modules to find.
const EVERY_MACHINE: u64 = 1 << 12;

/// The kernel's taint flags as a notice. They are set by what was loaded or
/// went wrong, and the kernel never clears them.
pub fn from_taint(mask: u64) -> Option<Notice> {
    let said = mask & !EVERY_MACHINE;
    let flags: String = TAINTS
        .chars()
        .enumerate()
        .filter(|(bit, _)| said >> bit & 1 == 1)
        .map(|(_, letter)| letter)
        .collect();
    (!flags.is_empty()).then(|| Notice {
        signal: Signal::Tainted,
        line: format!("the kernel is tainted: flags {flags} (mask {mask:#x})"),
        subject: flags,
        count: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_in_the_guest_cannot_make_a_notice() {
        let record = |facility, text: &str| Record {
            seq: 1,
            time_ns: 0,
            level: 4,
            facility,
            text: text.into(),
        };
        let line = "Out of memory: Killed process 71 (tail) total-vm:1kB";
        let notices = from_log(&[record(1, line), record(0, line), record(0, line)]);
        assert_eq!(notices.len(), 1);
        assert_eq!((notices[0].subject.as_str(), notices[0].count), ("tail", 2));
        assert_eq!(
            from_log(&[record(1, "Kernel panic - not syncing: x")]),
            Vec::new()
        );
        assert_eq!(from_taint(0x1000), None);
        assert_eq!(from_taint(0x1002).map(|n| n.subject), Some("F".into()));
    }
}
