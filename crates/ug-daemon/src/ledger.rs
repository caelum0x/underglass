//! What is open on one machine. A finding is new once; it stays while scans see
//! it; it is cleared when enough scans that could have seen it did not.

use serde::{Deserialize, Serialize};

use crate::notice::Notice;
use crate::report::{FindingRecord, ScanReport};

/// The most kept of one machine: a guest chooses how much there is to find.
const MOST_FINDINGS: usize = 1000;
const MOST_NOTICES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tracked {
    #[serde(flatten)]
    pub finding: FindingRecord,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    /// Scans in a row that should have seen it and did not.
    pub missed: u32,
    /// Its machine went. It keeps its first time in case the machine wakes.
    pub dormant: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noticed {
    #[serde(flatten)]
    pub notice: Notice,
    pub first_seen_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClearedWhy {
    /// Scans stopped seeing it.
    NotSeen,
    MachineGone,
    /// The machine booted again: its memory is another.
    Restarted,
    /// This program no longer has the check that made it.
    CheckRemoved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Found(Tracked),
    Cleared(Tracked, ClearedWhy),
    Noticed(Noticed),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    findings: Vec<Tracked>,
    notices: Vec<Noticed>,
}

impl Ledger {
    /// The findings open now.
    pub fn open(&self) -> impl Iterator<Item = &Tracked> {
        self.findings.iter().filter(|tracked| !tracked.dormant)
    }

    pub fn notices(&self) -> &[Noticed] {
        &self.notices
    }

    /// Takes in one scan. `checks` are the names of those this program has.
    pub fn apply(
        &mut self,
        report: &ScanReport,
        checks: &[String],
        clear_after: u32,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        let answered = |name: &str| {
            report
                .checks
                .iter()
                .any(|run| run.name == name && run.error.is_none())
        };
        let mut kept = Vec::with_capacity(self.findings.len());
        for mut tracked in std::mem::take(&mut self.findings) {
            let again = report
                .findings
                .iter()
                .find(|finding| finding.same(&tracked.finding));
            if let Some(finding) = again {
                tracked.finding = finding.clone();
                tracked.last_seen_ms = report.at_ms;
                tracked.missed = 0;
                if std::mem::take(&mut tracked.dormant) {
                    changes.push(Change::Found(tracked.clone()));
                }
            } else if !tracked.dormant {
                if !checks.contains(&tracked.finding.check) {
                    changes.push(Change::Cleared(tracked, ClearedWhy::CheckRemoved));
                    continue;
                }
                // A check that could not look says nothing about what is gone.
                if answered(&tracked.finding.check) {
                    tracked.missed += 1;
                    if tracked.missed >= clear_after {
                        changes.push(Change::Cleared(tracked, ClearedWhy::NotSeen));
                        continue;
                    }
                }
            }
            kept.push(tracked);
        }
        for finding in &report.findings {
            let known = kept.iter().any(|t| t.finding.same(finding));
            if known || kept.len() >= MOST_FINDINGS {
                continue;
            }
            let tracked = Tracked {
                finding: finding.clone(),
                first_seen_ms: report.at_ms,
                last_seen_ms: report.at_ms,
                missed: 0,
                dormant: false,
            };
            changes.push(Change::Found(tracked.clone()));
            kept.push(tracked);
        }
        self.findings = kept;
        self.take_notices(report, &mut changes);
        changes
    }

    /// Notices are history: the log wraps and drops them, and they stay told.
    fn take_notices(&mut self, report: &ScanReport, changes: &mut Vec<Change>) {
        for notice in &report.notices {
            let room = self.notices.len() < MOST_NOTICES;
            match self.notices.iter_mut().find(|n| n.notice.same(notice)) {
                Some(seen) => seen.notice.count = seen.notice.count.max(notice.count),
                None if room => {
                    let noticed = Noticed {
                        notice: notice.clone(),
                        first_seen_ms: report.at_ms,
                    };
                    changes.push(Change::Noticed(noticed.clone()));
                    self.notices.push(noticed);
                }
                None => {}
            }
        }
    }

    /// The machine went: what was open is closed, and remembered.
    pub fn gone(&mut self) -> Vec<Change> {
        let mut changes = Vec::new();
        for tracked in self.findings.iter_mut().filter(|t| !t.dormant) {
            tracked.dormant = true;
            changes.push(Change::Cleared(tracked.clone(), ClearedWhy::MachineGone));
        }
        changes
    }

    /// The machine booted again: everything known of its memory is void.
    pub fn restarted(&mut self) -> Vec<Change> {
        let changes = self
            .findings
            .drain(..)
            .filter(|t| !t.dormant)
            .map(|t| Change::Cleared(t, ClearedWhy::Restarted))
            .collect();
        self.notices.clear();
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::CheckRun;

    fn report(at_ms: u64, subjects: &[&str], error: Option<&str>) -> ScanReport {
        ScanReport {
            at_ms,
            checks: vec![CheckRun {
                name: "modules".into(),
                error: error.map(str::to_owned),
                findings: subjects.len(),
                millis: 0.0,
            }],
            findings: subjects
                .iter()
                .map(|subject| FindingRecord {
                    check: "modules".into(),
                    kind: "hidden-module".into(),
                    subject: (*subject).into(),
                    detail: String::new(),
                    address: None,
                    pid: None,
                    seen_in: Vec::new(),
                    missing_from: Vec::new(),
                })
                .collect(),
            ..ScanReport::default()
        }
    }

    #[test]
    fn told_once_and_never_cleared_by_a_look_that_failed() {
        let checks = vec!["modules".to_owned()];
        let mut ledger = Ledger::default();
        let first = ledger.apply(&report(10, &["hide"], None), &checks, 2);
        assert!(matches!(first.as_slice(), [Change::Found(t)] if t.first_seen_ms == 10));
        assert!(
            ledger
                .apply(&report(20, &["hide"], None), &checks, 2)
                .is_empty()
        );
        // Three looks that could not look: still open.
        for at in [30, 40, 50] {
            assert!(
                ledger
                    .apply(&report(at, &[], Some("torn")), &checks, 2)
                    .is_empty()
            );
        }
        assert!(ledger.apply(&report(60, &[], None), &checks, 2).is_empty());
        let gone = ledger.apply(&report(70, &[], None), &checks, 2);
        assert!(matches!(
            gone.as_slice(),
            [Change::Cleared(t, ClearedWhy::NotSeen)] if t.first_seen_ms == 10
        ));
        assert_eq!(ledger.open().count(), 0);
    }

    #[test]
    fn a_machine_that_wakes_keeps_the_first_time() {
        let checks = vec!["modules".to_owned()];
        let mut ledger = Ledger::default();
        ledger.apply(&report(10, &["hide"], None), &checks, 1);
        assert_eq!(ledger.gone().len(), 1);
        assert_eq!(ledger.open().count(), 0);
        let back = ledger.apply(&report(90, &["hide"], None), &checks, 1);
        assert!(matches!(back.as_slice(), [Change::Found(t)] if t.first_seen_ms == 10));
    }
}
