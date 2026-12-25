//! Where the bytes of a region sit in the guest's physical address space.

use crate::run::Run;

/// A virtax x86-64 machine has no RAM between 3 GiB and 4 GiB: what does not
/// fit below continues at 4 GiB (`worker/vmm/src/vm/arch/x86_64/layout.rs`).
const LOW_END: u64 = 3 << 30;
const HIGH: u64 = 4 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    pub gpa: u64,
    pub offset: u64,
    pub len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysMap {
    stretches: Vec<Stretch>,
}

impl PhysMap {
    /// The map of a machine with `size` bytes of boot memory. Memory plugged
    /// in later is not mapped.
    pub fn x86(size: u64) -> Self {
        let low = size.min(LOW_END);
        let mut stretches = vec![Stretch {
            gpa: 0,
            offset: 0,
            len: low,
        }];
        if size > low {
            stretches.push(Stretch {
                gpa: HIGH,
                offset: low,
                len: size - low,
            });
        }
        Self { stretches }
    }

    /// One past the highest guest physical address.
    pub fn top(&self) -> u64 {
        self.stretches.last().map_or(0, |s| s.gpa + s.len)
    }

    /// The parts of `gpa..gpa+len` that are RAM, as stretches of the region.
    pub fn parts(&self, gpa: u64, len: u64) -> impl Iterator<Item = Stretch> + '_ {
        let end = gpa.saturating_add(len);
        self.stretches.iter().filter_map(move |s| {
            let start = gpa.max(s.gpa);
            let stop = end.min(s.gpa + s.len);
            (start < stop).then(|| Stretch {
                gpa: start,
                offset: s.offset + (start - s.gpa),
                len: stop - start,
            })
        })
    }

    /// Runs of region offsets (as `holds` gives them) as guest physical runs.
    pub fn to_gpa(&self, offsets: impl IntoIterator<Item = Run>) -> Vec<Run> {
        let mut out = Vec::new();
        for run in offsets {
            for s in &self.stretches {
                let start = run.start.max(s.offset);
                let stop = run.end().min(s.offset + s.len);
                if start < stop {
                    out.push(Run {
                        start: s.gpa + (start - s.offset),
                        len: stop - start,
                    });
                }
            }
        }
        out
    }
}
