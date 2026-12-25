//! One cache and one set of counters over any source of pages.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use crate::PAGE;
use crate::cache::PageCache;
use crate::error::MemError;
use crate::run::Run;
use crate::source::PageSource;

/// Pages kept: 64 MiB, more than the page tables and structures of one walk.
const CACHED_PAGES: usize = 16 * 1024;
/// A read this long is a sweep: it goes past the cache instead of flushing it.
const PAST_THE_CACHE: u64 = 16 * PAGE;
/// The most asked of a source in one call.
const AT_ONCE: u64 = 4 << 20;

/// What reading a machine cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// Bytes the source was asked for.
    pub bytes_read: u64,
    /// Calls on the source.
    pub reads: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

/// Guest physical memory as the walkers see it.
pub trait GuestPhys: Send + Sync {
    /// One past the highest guest physical address.
    fn size(&self) -> u64;
    fn read(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError>;
    /// The runs of the machine's own layer.
    fn written(&self) -> Result<Vec<Run>, MemError>;
    fn stats(&self) -> Stats;
    /// Drops every cached page, so that the next read sees the machine as it is now.
    fn refresh(&self) -> Result<(), MemError>;
}

pub struct Memory<S> {
    source: S,
    cache: Mutex<PageCache>,
    bytes_read: AtomicU64,
    reads: AtomicU64,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<S: PageSource> Memory<S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            cache: Mutex::new(PageCache::new(CACHED_PAGES)),
            bytes_read: AtomicU64::new(0),
            reads: AtomicU64::new(0),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    fn cache(&self) -> MutexGuard<'_, PageCache> {
        // A cache left by a thread that panicked holds whole pages or nothing.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        self.source.fetch(gpa, into)?;
        self.bytes_read
            .fetch_add(into.len() as u64, Ordering::Relaxed);
        self.reads.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn read_page(&self, page: u64, offset: usize, into: &mut [u8]) -> Result<(), MemError> {
        let range = offset..offset + into.len();
        if let Some(bytes) = self.cache().get(page) {
            into.copy_from_slice(&bytes[range]);
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let mut bytes = [0; PAGE as usize];
        self.fetch(page, &mut bytes)?;
        into.copy_from_slice(&bytes[range]);
        self.misses.fetch_add(1, Ordering::Relaxed);
        self.cache().put(page, &bytes);
        Ok(())
    }
}

impl<S: PageSource> GuestPhys for Memory<S> {
    fn size(&self) -> u64 {
        self.source.size()
    }

    fn read(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        let len = into.len() as u64;
        match gpa.checked_add(len) {
            Some(end) if end <= self.size() => {}
            _ => return Err(MemError::OutOfRange { gpa, len }),
        }
        let mut done = 0;
        while done < len {
            let at = gpa + done;
            let offset = at % PAGE;
            let left = len - done;
            let into = &mut into[done as usize..];
            if offset == 0 && left >= PAST_THE_CACHE {
                let take = (left - left % PAGE).min(AT_ONCE);
                self.fetch(at, &mut into[..take as usize])?;
                done += take;
            } else {
                let take = (PAGE - offset).min(left);
                self.read_page(at - offset, offset as usize, &mut into[..take as usize])?;
                done += take;
            }
        }
        Ok(())
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        self.source.written()
    }

    fn stats(&self) -> Stats {
        Stats {
            bytes_read: self.bytes_read.load(Ordering::Relaxed),
            reads: self.reads.load(Ordering::Relaxed),
            cache_hits: self.hits.load(Ordering::Relaxed),
            cache_misses: self.misses.load(Ordering::Relaxed),
        }
    }

    fn refresh(&self) -> Result<(), MemError> {
        self.source.refresh()?;
        self.cache().clear();
        Ok(())
    }
}
