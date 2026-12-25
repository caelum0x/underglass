//! A fork as its own layer over what it shares with its siblings.
//!
//! A page a machine never wrote comes from the layers under its own, and forks
//! of one point have the same layers there. So such a page is read from the
//! module once, for whichever sibling asks first, and served from memory for
//! all the others: scanning a fleet costs what its machines wrote, not their RAM.
//!
//! A page is shared only after the own layer was asked again and still does not
//! hold it: the machine runs, and may write between the question and the read.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::PAGE;
use crate::error::MemError;
use crate::run::{Run, RunSet};
use crate::source::PageSource;

const BYTES: usize = PAGE as usize;
/// Pages waiting to be shared before the own layer is asked again: 16 MiB.
const MOST_STAGED: usize = 4096;
/// Pages a parent keeps: 4 GiB, more than the parent of the machines tested.
const MOST_SHARED: usize = 1 << 20;

/// `None` is a page of zeros, which most of a machine's memory is.
type Page = Option<Box<[u8]>>;

fn keep(bytes: &[u8]) -> Page {
    bytes.iter().any(|b| *b != 0).then(|| bytes.into())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ParentStats {
    pub pages_held: u64,
    pub pages_served: u64,
}

/// What the forks of one point share. Give the same one to all of them, and
/// only to them: the caller knows the lineage, the module does not tell it.
#[derive(Default)]
pub struct Parent {
    pages: Mutex<HashMap<u64, Page>>,
    served: AtomicU64,
}

impl Parent {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn stats(&self) -> ParentStats {
        ParentStats {
            pages_held: self.pages().len() as u64,
            pages_served: self.served.load(Ordering::Relaxed),
        }
    }

    fn pages(&self) -> MutexGuard<'_, HashMap<u64, Page>> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, page: u64, into: &mut [u8]) -> bool {
        match self.pages().get(&page) {
            Some(Some(bytes)) => into.copy_from_slice(bytes),
            Some(None) => into.fill(0),
            None => return false,
        }
        self.served.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn put(&self, page: u64, bytes: Page) {
        let mut pages = self.pages();
        if pages.len() < MOST_SHARED {
            pages.entry(page).or_insert(bytes);
        }
    }
}

#[derive(Default)]
struct State {
    own: RunSet,
    staged: HashMap<u64, Page>,
}

pub struct ForkSource<S> {
    fork: S,
    parent: Arc<Parent>,
    state: Mutex<State>,
    fetched: AtomicU64,
}

impl<S: PageSource> ForkSource<S> {
    /// `fork` reads the whole machine and says what its own layer holds.
    pub fn new(fork: S, parent: Arc<Parent>) -> Result<Self, MemError> {
        let own = RunSet::new(fork.written()?);
        Ok(Self {
            fork,
            parent,
            fetched: AtomicU64::new(0),
            state: Mutex::new(State {
                own,
                staged: HashMap::new(),
            }),
        })
    }

    /// Bytes that had to be read from the fork itself.
    pub fn fork_bytes(&self) -> u64 {
        self.fetched.load(Ordering::Relaxed)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for the own layer again and shares the staged pages it still does
    /// not hold.
    fn settle(&self) -> Result<(), MemError> {
        let now = RunSet::new(self.fork.written()?);
        let mut state = self.state();
        for (page, bytes) in state.staged.drain() {
            if !now.contains(page) {
                self.parent.put(page, bytes);
            }
        }
        state.own = now;
        Ok(())
    }

    /// Reads `gpa..` from the fork itself and stages what is not its own.
    fn read_fork(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        self.fork.fetch(gpa, into)?;
        self.fetched.fetch_add(into.len() as u64, Ordering::Relaxed);
        let mut state = self.state();
        for (index, bytes) in into.chunks(BYTES).enumerate() {
            let page = gpa + index as u64 * PAGE;
            if !state.own.contains(page) {
                state.staged.insert(page, keep(bytes));
            }
        }
        Ok(())
    }
}

impl<S: PageSource> PageSource for ForkSource<S> {
    fn size(&self) -> u64 {
        self.fork.size()
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        // Pages nobody has read yet are asked for together.
        let mut missing: Option<(usize, usize)> = None;
        for index in 0..into.len() / BYTES {
            let page = gpa + index as u64 * PAGE;
            let start = index * BYTES;
            let shared = !self.state().own.contains(page)
                && self.parent.get(page, &mut into[start..start + BYTES]);
            match (&mut missing, shared) {
                (Some((_, end)), false) => *end = start + BYTES,
                (None, false) => missing = Some((start, start + BYTES)),
                (Some((from, to)), true) => {
                    let (from, to) = (*from, *to);
                    self.read_fork(gpa + from as u64, &mut into[from..to])?;
                    missing = None;
                }
                (None, true) => {}
            }
        }
        if let Some((from, to)) = missing {
            self.read_fork(gpa + from as u64, &mut into[from..to])?;
        }
        if self.state().staged.len() >= MOST_STAGED {
            self.settle()?;
        }
        Ok(())
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(self.state().own.runs().to_vec())
    }

    fn refresh(&self) -> Result<(), MemError> {
        self.fork.refresh()?;
        self.settle()
    }
}
