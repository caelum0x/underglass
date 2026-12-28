//! The census summed up: by kind, by owner, over all frames or over those
//! that were written.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use ug_mem::PAGE;

use crate::census::{Category, Census, Owner};

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    #[serde(flatten)]
    pub owner: Owner,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sum {
    pub category: Category,
    pub title: &'static str,
    pub bytes: u64,
    /// The largest owners, largest first.
    pub owners: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub bytes: u64,
    pub kinds: Vec<Sum>,
}

impl Report {
    /// Sums the frames given, `most` owners named for each kind.
    pub fn of(census: &Census, frames: impl IntoIterator<Item = usize>, most: usize) -> Self {
        let mut held: HashMap<u32, u64> = HashMap::new();
        for frame in frames {
            if let Some(id) = census.owner_id(frame) {
                *held.entry(id).or_default() += PAGE;
            }
        }
        let mut kinds: BTreeMap<Category, Vec<Line>> = BTreeMap::new();
        for (id, bytes) in held {
            let Some(owner) = census.owners().get(id as usize) else {
                continue;
            };
            if owner.category == Category::NoMemory {
                continue;
            }
            let owner = owner.clone();
            kinds
                .entry(owner.category)
                .or_default()
                .push(Line { owner, bytes });
        }
        let mut kinds: Vec<Sum> = kinds
            .into_iter()
            .map(|(category, mut owners)| {
                owners.sort_by(|a, b| {
                    b.bytes
                        .cmp(&a.bytes)
                        .then_with(|| a.owner.shown().cmp(&b.owner.shown()))
                });
                let bytes = owners.iter().map(|line| line.bytes).sum();
                owners.truncate(most);
                Sum {
                    category,
                    title: category.title(),
                    bytes,
                    owners,
                }
            })
            .collect();
        kinds.sort_by_key(|sum| std::cmp::Reverse(sum.bytes));
        Self {
            bytes: kinds.iter().map(|sum| sum.bytes).sum(),
            kinds,
        }
    }

    pub fn held_by(&self, category: Category) -> u64 {
        self.kinds
            .iter()
            .find(|sum| sum.category == category)
            .map_or(0, |sum| sum.bytes)
    }

    /// What the report says to whoever pays for this memory, in sentences.
    pub fn advice(&self) -> Vec<String> {
        let mut said = Vec::new();
        if self.bytes == 0 {
            return said;
        }
        let part = |bytes: u64| 100.0 * bytes as f64 / self.bytes as f64;
        let free = self.held_by(Category::Free);
        if part(free) >= 10.0 {
            said.push(format!(
                "{} ({:.0} %) is free inside the guest: the host keeps it for a machine that uses none of it.",
                size(free),
                part(free)
            ));
        }
        let cached = self.held_by(Category::FileCache);
        if part(cached) >= 10.0 {
            said.push(format!(
                "{} ({:.0} %) is cached files, which the guest can drop and read again.",
                size(cached),
                part(cached)
            ));
        }
        let own = self.held_by(Category::Process);
        said.push(format!(
            "{} ({:.0} %) is what programs themselves hold.",
            size(own),
            part(own)
        ));
        said
    }
}

/// `4 KiB`, `12.3 MiB`, `1.90 GiB`.
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1 << 20 => format!("{} KiB", b >> 10),
        b if b < 1 << 30 => format!("{:.1} MiB", b as f64 / f64::from(1 << 20)),
        b => format!("{:.2} GiB", b as f64 / f64::from(1 << 30)),
    }
}
