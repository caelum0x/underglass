//! Everything the daemon knows: the machines, what is open on each, and the
//! events told so far. All of it is kept on disk, so a restart loses nothing
//! and tells nothing twice.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::ledger::{Change, ClearedWhy, Ledger, Noticed, Tracked};
use crate::quarantine;
use crate::report::{CheckRun, Guest, ScanReport};
use crate::schedule::Looked;
use crate::source::{Seen, stamp};

/// Events kept for those who ask what happened since they last looked.
const MOST_EVENTS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum What {
    Came {
        size: u64,
    },
    Went,
    Captured,
    Restarted,
    Found {
        finding: Box<Tracked>,
        /// Commands an operator may run; Underglass runs none of them.
        quarantine: Vec<String>,
    },
    Cleared {
        finding: Box<Tracked>,
        why: ClearedWhy,
    },
    Notice {
        notice: Noticed,
    },
    ScanFailed {
        error: String,
    },
    ScanRecovered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub at_ms: u64,
    pub machine: String,
    #[serde(flatten)]
    pub what: What,
}

/// The last look at a machine, in a few numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Last {
    pub at_ms: u64,
    pub millis: f64,
    pub bytes_read: u64,
    pub complete: bool,
    pub trouble: Option<String>,
    pub checks: Vec<CheckRun>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub machine: String,
    pub own: String,
    pub size: u64,
    pub written_pages: u64,
    pub born_ns: Option<u64>,
    pub captured: bool,
    pub came_ms: u64,
    pub gone_ms: Option<u64>,
    pub looked: Looked,
    pub last: Option<Last>,
    pub guest: Option<Guest>,
    /// The host's time, in seconds, at which its kernel says it started.
    pub booted_s: Option<u64>,
    pub family: Option<String>,
    pub ledger: Ledger,
}

impl Machine {
    pub fn present(&self) -> bool {
        self.gone_ms.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Totals {
    pub scans_complete: u64,
    pub scans_incomplete: u64,
    pub scans_failed: u64,
    pub scan_millis: f64,
    /// Scans that took at most each of `metrics::BUCKETS` milliseconds.
    pub buckets: Vec<u64>,
    pub bytes_read: u64,
    pub findings: u64,
    pub notices: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// By the name of the machine's memory.
    pub machines: BTreeMap<String, Machine>,
    pub events: VecDeque<Event>,
    /// The number of the last event.
    pub seq: u64,
    pub totals: Totals,
}

impl Book {
    fn say(&mut self, at_ms: u64, machine: &str, what: What) {
        self.seq += 1;
        self.events.push_back(Event {
            seq: self.seq,
            at_ms,
            machine: machine.to_owned(),
            what,
        });
        while self.events.len() > MOST_EVENTS {
            self.events.pop_front();
        }
    }

    fn tell(&mut self, at_ms: u64, machine: &str, changes: Vec<Change>) {
        for change in changes {
            let what = match change {
                Change::Found(finding) => {
                    self.totals.findings += 1;
                    What::Found {
                        finding: Box::new(finding),
                        quarantine: quarantine::commands(machine),
                    }
                }
                Change::Cleared(finding, why) => What::Cleared {
                    finding: Box::new(finding),
                    why,
                },
                Change::Noticed(notice) => {
                    self.totals.notices += 1;
                    What::Notice { notice }
                }
            };
            self.say(at_ms, machine, what);
        }
    }

    /// The events after number `since`, and how many of those are lost.
    pub fn since(&self, since: u64) -> (Vec<Event>, u64) {
        let events: Vec<Event> = self
            .events
            .iter()
            .filter(|e| e.seq > since)
            .cloned()
            .collect();
        let oldest = events.first().map_or(self.seq + 1, |e| e.seq);
        (events, oldest.saturating_sub(since + 1))
    }

    /// Takes in a listing. Returns whether anything changed.
    pub fn observe(&mut self, seen: &[Seen], now_ms: u64, dated: bool, keep_gone_s: u64) -> bool {
        let mut changed = false;
        for one in seen {
            let born = dated.then(|| stamp(&one.own)).flatten();
            let back = self.machines.get(&one.key).is_none_or(|m| !m.present());
            let machine = self.machines.entry(one.key.clone()).or_default();
            // A dump written again has another name too, and was not captured.
            let captured = dated && !back && machine.own != one.own;
            if back {
                machine.came_ms = now_ms;
                machine.gone_ms = None;
                machine.born_ns = machine.born_ns.or(born);
                // Its memory is another one until a look says it is the same.
                machine.looked.at_ms = None;
            }
            machine.captured |= captured;
            machine.machine.clone_from(&one.machine);
            machine.own.clone_from(&one.own);
            machine.size = one.size;
            machine.written_pages = one.written_pages;
            changed |= back || captured;
            if back {
                self.say(now_ms, &one.machine, What::Came { size: one.size });
            }
            if captured {
                self.say(now_ms, &one.machine, What::Captured);
            }
        }
        let went: Vec<String> = self
            .machines
            .iter()
            .filter(|(key, m)| m.present() && !seen.iter().any(|s| &s.key == *key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in went {
            let Some(machine) = self.machines.get_mut(&key) else {
                continue;
            };
            machine.gone_ms = Some(now_ms);
            let id = machine.machine.clone();
            let changes = machine.ledger.gone();
            self.tell(now_ms, &id, changes);
            self.say(now_ms, &id, What::Went);
            changed = true;
        }
        let before = self.machines.len();
        self.machines.retain(|_, m| {
            m.gone_ms
                .is_none_or(|at| now_ms.saturating_sub(at) / 1000 <= keep_gone_s)
        });
        changed || before != self.machines.len()
    }

    /// Takes in one scan of the machine `key`. `written` and `own` are what the
    /// listing said when the scan began.
    pub fn record(
        &mut self,
        key: &str,
        report: ScanReport,
        began: &Seen,
        checks: &[String],
        clear_after: u32,
    ) {
        let at = report.at_ms;
        let Some(machine) = self.machines.get_mut(key) else {
            return;
        };
        if !machine.present() {
            return;
        }
        let id = machine.machine.clone();
        let restarted = matches!(
            (&machine.family, &report.family),
            (Some(before), Some(now)) if before != now
        );
        let mut changes = Vec::new();
        if restarted {
            changes = machine.ledger.restarted();
            machine.born_ns = stamp(&machine.own).filter(|_| machine.born_ns.is_some());
            machine.captured = false;
        }
        changes.extend(machine.ledger.apply(&report, checks, clear_after));

        let complete = report.complete();
        let failed = report.error.is_some();
        // No check at all is a fact of this program, not trouble with a machine.
        let trouble = report.trouble();
        let before = machine.last.as_ref().and_then(|l| l.trouble.clone());
        machine.looked = Looked {
            at_ms: Some(at),
            written_pages: began.written_pages,
            own: began.own.clone(),
            failed_in_a_row: if failed {
                machine.looked.failed_in_a_row.saturating_add(1)
            } else {
                0
            },
        };
        if let Some(guest) = report.guest {
            machine.booted_s = guest.uptime_s.map(|up| (at / 1000).saturating_sub(up));
            machine.guest = Some(guest);
        }
        machine.family = report.family.or_else(|| machine.family.take());
        machine.last = Some(Last {
            at_ms: at,
            millis: report.millis,
            bytes_read: report.bytes_read,
            complete,
            trouble: trouble.clone(),
            checks: report.checks,
        });

        self.totals.scans_failed += u64::from(failed);
        self.totals.scans_complete += u64::from(complete);
        self.totals.scans_incomplete += u64::from(!failed && !complete);
        self.totals.scan_millis += report.millis;
        self.totals.bytes_read += report.bytes_read;
        self.totals.buckets.resize(crate::metrics::BUCKETS.len(), 0);
        for (count, most) in self.totals.buckets.iter_mut().zip(crate::metrics::BUCKETS) {
            *count += u64::from(report.millis <= most);
        }

        if restarted {
            self.say(at, &id, What::Restarted);
        }
        self.tell(at, &id, changes);
        match (before, trouble) {
            (None, Some(error)) => self.say(at, &id, What::ScanFailed { error }),
            (Some(_), None) => self.say(at, &id, What::ScanRecovered),
            _ => {}
        }
    }

    /// The one machine `wanted` means: its id, the name of its memory, its
    /// hostname, or the only one whose id starts with it.
    pub fn resolve(&self, wanted: &str) -> Result<String, String> {
        let present = || self.machines.iter().filter(|(_, m)| m.present());
        let exact: Vec<&String> = present()
            .filter(|(key, m)| *key == wanted || m.machine == wanted)
            .map(|(key, _)| key)
            .collect();
        let named = || {
            present()
                .filter(|(_, m)| m.guest.as_ref().is_some_and(|g| g.hostname == wanted))
                .map(|(key, _)| key)
                .collect::<Vec<_>>()
        };
        let starting = || {
            present()
                .filter(|(_, m)| !wanted.is_empty() && m.machine.starts_with(wanted))
                .map(|(key, _)| key)
                .collect::<Vec<_>>()
        };
        let found = [exact, named(), starting()]
            .into_iter()
            .find(|found| !found.is_empty())
            .unwrap_or_default();
        match found.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(format!("no machine here is called {wanted}")),
            many => Err(format!("{wanted} names {} machines", many.len())),
        }
    }
}
