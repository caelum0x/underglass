//! A dump with some of its pages replaced: the file itself is never changed.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use ug_mem::{DumpSource, MemError, PAGE, PageSource, Run};

pub type Page = Box<[u8; PAGE as usize]>;
/// The pages any reader asked for.
pub type Seen = Arc<Mutex<BTreeSet<u64>>>;

pub struct Damaged {
    pub base: Arc<DumpSource>,
    pub size: u64,
    pub changed: HashMap<u64, Page>,
    pub seen: Option<Seen>,
}

impl PageSource for Damaged {
    fn size(&self) -> u64 {
        self.size
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        let len = into.len() as u64;
        if gpa.checked_add(len).is_none_or(|end| end > self.size) {
            return Err(MemError::OutOfRange { gpa, len });
        }
        self.base.fetch(gpa, into)?;
        for (at, chunk) in into.chunks_mut(PAGE as usize).enumerate() {
            let page = gpa + at as u64 * PAGE;
            if let Some(seen) = &self.seen {
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(page);
            }
            if let Some(other) = self.changed.get(&page) {
                chunk.copy_from_slice(&other[..chunk.len()]);
            }
        }
        Ok(())
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(vec![Run {
            start: 0,
            len: self.size,
        }])
    }
}
