use serde::Serialize;

/// A stretch of guest physical memory, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Run {
    pub start: u64,
    pub len: u64,
}

impl Run {
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.len)
    }
}

/// Runs sorted by address, none touching the next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunSet {
    runs: Vec<Run>,
}

impl RunSet {
    pub fn new(runs: impl IntoIterator<Item = Run>) -> Self {
        let mut runs: Vec<Run> = runs.into_iter().filter(|r| r.len > 0).collect();
        runs.sort_unstable_by_key(|r| r.start);
        let mut merged: Vec<Run> = Vec::with_capacity(runs.len());
        for run in runs {
            match merged.last_mut() {
                Some(last) if run.start <= last.end() => {
                    last.len = last.end().max(run.end()) - last.start;
                }
                _ => merged.push(run),
            }
        }
        Self { runs: merged }
    }

    pub fn contains(&self, address: u64) -> bool {
        let after = self.runs.partition_point(|r| r.start <= address);
        after > 0 && address < self.runs[after - 1].end()
    }

    pub fn bytes(&self) -> u64 {
        self.runs.iter().map(|r| r.len).sum()
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// Both sets together.
    pub fn union(&self, other: &RunSet) -> RunSet {
        RunSet::new(self.runs.iter().chain(&other.runs).copied())
    }
}
