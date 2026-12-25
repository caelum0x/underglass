//! The daemon at work: one thread lists the machines and says which are due,
//! a few others look at them. Nothing is told to anyone before it is on disk.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ug_kernel::Check;
use ug_session::Session;

use crate::book::Book;
use crate::config::Config;
use crate::proto::{Detail, Fleet, detail, row};
use crate::report::ScanReport;
use crate::schedule::due;
use crate::source::{Seen, Source};
use crate::{metrics, now_ms, scan, state};

/// What the daemon is made of, all of it opened before it locks itself in.
pub struct Parts {
    pub config: Config,
    pub source: Box<dyn Source>,
    pub session: Session,
    pub checks: Vec<Box<dyn Check>>,
    /// What is left of the run before.
    pub book: Book,
}

#[derive(Default)]
struct Inner {
    book: Book,
    listed: BTreeMap<String, Seen>,
    queue: VecDeque<Seen>,
    busy: BTreeSet<String>,
    asked: BTreeSet<String>,
    /// Scans finished, of each machine.
    rounds: BTreeMap<String, u64>,
    list_error: Option<String>,
    list_errors: u64,
    save_error: Option<String>,
    sandbox: String,
}

pub struct Engine {
    config: Config,
    source: Box<dyn Source>,
    session: Session,
    checks: Vec<Box<dyn Check>>,
    names: Vec<String>,
    started_ms: u64,
    /// Held over a listing and its taking in, so that two cannot pass each other.
    listing: Mutex<()>,
    inner: Mutex<Inner>,
    /// Something was told or a scan ended.
    news: Condvar,
    /// There is a machine to look at.
    work: Condvar,
    /// The lister should not sleep on.
    wake: Condvar,
    stop: AtomicBool,
}

impl Engine {
    pub fn new(parts: Parts) -> Arc<Self> {
        let names = parts.checks.iter().map(|c| c.name().to_owned()).collect();
        Arc::new(Self {
            names,
            config: parts.config,
            source: parts.source,
            session: parts.session,
            checks: parts.checks,
            started_ms: now_ms(),
            listing: Mutex::new(()),
            inner: Mutex::new(Inner {
                book: parts.book,
                ..Inner::default()
            }),
            news: Condvar::new(),
            work: Condvar::new(),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        // Every change to the book is made whole before anything can panic.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub fn set_sandbox(&self, told: String) {
        self.inner().sandbox = told;
    }

    /// The lister and the workers.
    pub fn start(self: &Arc<Self>) -> std::io::Result<Vec<JoinHandle<()>>> {
        let mut threads = Vec::new();
        let engine = self.clone();
        let lister = thread::Builder::new().name("list".into());
        threads.push(lister.spawn(move || engine.lister())?);
        for number in 0..self.config.scan.workers {
            let engine = self.clone();
            let worker = thread::Builder::new().name(format!("scan-{number}"));
            threads.push(worker.spawn(move || engine.worker())?);
        }
        Ok(threads)
    }

    /// Ends the threads after their scan and writes the book a last time.
    pub fn stop(&self, threads: Vec<JoinHandle<()>>) {
        self.stop.store(true, Ordering::Release);
        let inner = self.inner();
        self.work.notify_all();
        self.wake.notify_all();
        self.news.notify_all();
        drop(inner);
        for thread in threads {
            if thread.join().is_err() {
                eprintln!("underglass: a thread had already failed");
            }
        }
        self.persist(&mut self.inner());
    }

    fn lister(&self) {
        let pause = Duration::from_millis(self.config.scan.tick_ms);
        while !self.stopped() {
            self.tick();
            let inner = self.inner();
            if !self.stopped() {
                drop(self.wake.wait_timeout(inner, pause));
            }
        }
    }

    /// One listing: follow who came and went, and queue who is due.
    pub fn tick(&self) {
        let _one_at_a_time = self.listing.lock().unwrap_or_else(PoisonError::into_inner);
        let listed = self.source.list();
        let now = now_ms();
        let mut inner = self.inner();
        let seen = match listed {
            Ok(seen) => seen,
            // A listing that failed says nothing about who is gone.
            Err(why) => {
                inner.list_errors += 1;
                if inner.list_error.as_ref() != Some(&why) {
                    eprintln!("underglass: the machines could not be listed: {why}");
                }
                inner.list_error = Some(why);
                return;
            }
        };
        inner.list_error = None;
        let dated = self.source.dated_layers();
        let keep = self.config.scan.keep_gone_s;
        let changed = inner.book.observe(&seen, now, dated, keep);
        inner.listed = seen.iter().map(|s| (s.key.clone(), s.clone())).collect();

        let mut ready: Vec<_> = seen
            .into_iter()
            .filter(|one| !inner.busy.contains(&one.key))
            .filter_map(|one| {
                let looked = &inner.book.machines.get(&one.key)?.looked;
                let asked = inner.asked.contains(&one.key);
                let why = due(looked, &one, now, &self.config.scan, asked)?;
                Some(((why, looked.at_ms), one))
            })
            .collect();
        ready.sort_by_key(|(order, _)| *order);
        inner.queue = ready.into_iter().map(|(_, one)| one).collect();
        if changed {
            self.persist(&mut inner);
            self.news.notify_all();
        }
        if !inner.queue.is_empty() {
            self.work.notify_all();
        }
    }

    fn worker(&self) {
        loop {
            let seen = {
                let mut inner = self.inner();
                loop {
                    if self.stopped() {
                        return;
                    }
                    if let Some(seen) = inner.queue.pop_front() {
                        inner.busy.insert(seen.key.clone());
                        inner.asked.remove(&seen.key);
                        break seen;
                    }
                    inner = self
                        .work
                        .wait(inner)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            self.look(&seen);
        }
    }

    fn look(&self, seen: &Seen) {
        let report = match self.source.open(&seen.key) {
            Ok(memory) => scan::scan(&self.session, memory, &self.checks, now_ms()),
            Err(why) => ScanReport::unread(now_ms(), why),
        };
        let clear_after = self.config.scan.clear_after;
        let mut inner = self.inner();
        inner
            .book
            .record(&seen.key, report, seen, &self.names, clear_after);
        inner.busy.remove(&seen.key);
        *inner.rounds.entry(seen.key.clone()).or_default() += 1;
        self.persist(&mut inner);
        self.news.notify_all();
    }

    /// Writes the book, and the metrics file where one is wanted. Called with
    /// the lock held: who waits for news reads only what is on disk.
    fn persist(&self, inner: &mut Inner) {
        let mut failed = state::save(&self.config.daemon.state, &inner.book)
            .err()
            .map(|e| format!("{}: {e}", self.config.daemon.state.display()));
        if let Some(file) = &self.config.metrics.file {
            let text = metrics::render(&inner.book, inner.list_errors, now_ms());
            if let Err(error) = state::replace(file, text.as_bytes(), 0o644) {
                failed = failed.or_else(|| Some(format!("{}: {error}", file.display())));
            }
        }
        if let Some(why) = failed
            .as_ref()
            .filter(|w| inner.save_error.as_ref() != Some(*w))
        {
            eprintln!("underglass: could not write: {why}");
        }
        inner.save_error = failed;
    }

    pub fn fleet(&self) -> Fleet {
        let inner = self.inner();
        let book = &inner.book;
        Fleet {
            daemon_version: env!("CARGO_PKG_VERSION").into(),
            started_ms: self.started_ms,
            now_ms: now_ms(),
            source: self.source.describe(),
            sandbox: inner.sandbox.clone(),
            checks: self.names.clone(),
            machines: book
                .machines
                .iter()
                .filter(|(_, m)| m.present())
                .map(|(key, m)| row(book, key, m))
                .collect(),
            list_error: inner.list_error.clone(),
            next_seq: book.seq,
        }
    }

    pub fn machine(&self, wanted: &str) -> Result<Detail, String> {
        let inner = self.inner();
        let key = inner.book.resolve(wanted)?;
        detail(&inner.book, &key).ok_or_else(|| format!("{wanted} went"))
    }

    pub fn metrics(&self) -> String {
        let inner = self.inner();
        metrics::render(&inner.book, inner.list_errors, now_ms())
    }

    /// Has the machines looked at now and waits for it. `None` in the error is
    /// a wait that ran out.
    pub fn scan_now(
        &self,
        wanted: Option<&str>,
        wait: Duration,
    ) -> Result<Vec<Detail>, Option<String>> {
        let until = Instant::now() + wait;
        // A machine made a moment ago is in this listing.
        self.tick();
        let mut inner = self.inner();
        let keys: Vec<String> = match wanted {
            Some(wanted) => vec![inner.book.resolve(wanted).map_err(Some)?],
            None => inner.listed.keys().cloned().collect(),
        };
        // A scan under way began before the question: the one after it answers.
        let targets: Vec<(String, u64)> = keys
            .iter()
            .map(|key| {
                let done = inner.rounds.get(key).copied().unwrap_or(0);
                let more = 1 + u64::from(inner.busy.contains(key));
                (key.clone(), done + more)
            })
            .collect();
        inner.asked.extend(keys.iter().cloned());
        self.wake.notify_all();
        loop {
            let waiting = targets.iter().any(|(key, target)| {
                inner.listed.contains_key(key)
                    && inner.rounds.get(key).copied().unwrap_or(0) < *target
            });
            if !waiting {
                break;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.stopped() {
                return Err(None);
            }
            (inner, _) = self
                .news
                .wait_timeout(inner, left)
                .unwrap_or_else(PoisonError::into_inner);
        }
        Ok(keys
            .iter()
            .filter_map(|key| detail(&inner.book, key))
            .collect())
    }

    /// The events after `since`, after waiting up to `wait` for the first.
    pub fn events(&self, since: u64, wait: Duration) -> (Vec<crate::book::Event>, u64, u64) {
        let until = Instant::now() + wait;
        let mut inner = self.inner();
        while inner.book.seq <= since && !self.stopped() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            (inner, _) = self
                .news
                .wait_timeout(inner, left)
                .unwrap_or_else(PoisonError::into_inner);
        }
        // A number from before the state was lost starts over.
        let since = if since > inner.book.seq { 0 } else { since };
        let (events, missed) = inner.book.since(since);
        (events, inner.book.seq, missed)
    }
}
