//! Which machine is looked at next. A machine that wrote a lot is looked at
//! soon, one that wrote nothing waits, and none waits longer than the longest
//! interval: a page written a second time does not raise the count.

use serde::{Deserialize, Serialize};

use crate::config::ScanSection;
use crate::source::Seen;

/// What was true of a machine when it was last looked at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    pub at_ms: Option<u64>,
    pub written_pages: u64,
    pub own: String,
    pub failed_in_a_row: u32,
}

/// Why a machine is due, the most pressing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Asked,
    New,
    /// It was captured or merged: its layer is another.
    LayerChanged,
    Wrote(std::cmp::Reverse<u64>),
    Stale,
}

pub fn due(
    looked: &Looked,
    seen: &Seen,
    now_ms: u64,
    scan: &ScanSection,
    asked: bool,
) -> Option<Why> {
    if asked {
        return Some(Why::Asked);
    }
    let Some(at) = looked.at_ms else {
        return Some(Why::New);
    };
    let age_s = now_ms.saturating_sub(at) / 1000;
    if age_s >= scan.max_interval_s {
        return Some(Why::Stale);
    }
    if age_s < scan.min_interval_s {
        return None;
    }
    // One failure is tried again soon: a fork is listed while its memory is
    // still being laid. A machine that fails twice waits, not to spin on it.
    match looked.failed_in_a_row {
        0 => {}
        1 => return Some(Why::Stale),
        _ => return None,
    }
    if looked.own != seen.own {
        return Some(Why::LayerChanged);
    }
    let new = seen.written_pages.saturating_sub(looked.written_pages);
    (new >= scan.written_pages).then_some(Why::Wrote(std::cmp::Reverse(new)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(written_pages: u64) -> Seen {
        Seen {
            key: "m".into(),
            machine: "m".into(),
            own: "m.1".into(),
            size: 1 << 30,
            written_pages,
        }
    }

    #[test]
    fn a_quiet_machine_waits_but_not_for_ever() {
        let scan = ScanSection::default();
        let looked = Looked {
            at_ms: Some(0),
            written_pages: 1000,
            own: "m.1".into(),
            failed_in_a_row: 0,
        };
        let ask = |now_s: u64, written| due(&looked, &seen(written), now_s * 1000, &scan, false);
        assert_eq!(ask(1, 100_000), None, "not twice within the least interval");
        assert_eq!(ask(30, 1000), None, "nothing new written");
        assert!(matches!(ask(30, 2000), Some(Why::Wrote(_))));
        assert_eq!(ask(120, 1000), Some(Why::Stale));
        let failed = |times| Looked {
            failed_in_a_row: times,
            ..looked.clone()
        };
        let again = |times| due(&failed(times), &seen(1000), 30_000, &scan, false);
        assert_eq!((again(1), again(2)), (Some(Why::Stale), None));
    }
}
