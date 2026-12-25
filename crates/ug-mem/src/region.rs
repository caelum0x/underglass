//! A region as the host module lists it, and how a person names one.

use serde::Serialize;

use crate::error::MemError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Region {
    /// The name of the memory the machine monitor takes: `virtax-mch_…`.
    pub memory: String,
    pub region: String,
    /// The layer that takes the machine's writes.
    pub own: String,
    pub size: u64,
    /// Pages of the own layer in memory, and put away.
    pub held_pages: u64,
    pub away_pages: u64,
    pub taken: bool,
    pub mapped: bool,
}

impl Region {
    /// The machine's id as the virtax API says it.
    pub fn machine(&self) -> &str {
        self.memory.strip_prefix("virtax-").unwrap_or(&self.memory)
    }
}

/// The one region `wanted` means: its memory name, machine id or region name,
/// or the only one whose id starts with it.
pub fn pick<'a>(regions: &'a [Region], wanted: &str) -> Result<&'a Region, MemError> {
    let exact = regions
        .iter()
        .find(|r| r.memory == wanted || r.region == wanted || r.machine() == wanted);
    if let Some(found) = exact {
        return Ok(found);
    }
    let starting: Vec<&Region> = regions
        .iter()
        .filter(|r| !wanted.is_empty() && r.machine().starts_with(wanted))
        .collect();
    match starting.as_slice() {
        [one] => Ok(one),
        [] => Err(MemError::NoSuchMachine(wanted.to_owned())),
        many => Err(MemError::Ambiguous {
            wanted: wanted.to_owned(),
            found: many
                .iter()
                .map(|r| r.machine())
                .collect::<Vec<_>>()
                .join(", "),
        }),
    }
}
