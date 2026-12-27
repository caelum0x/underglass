//! `ug-damage DUMP [--cases N] [--seed S] [--from N] [--only N] [--profile FILE]`
//!
//! Makes damaged copies of a real machine's memory and of the kernel profile and
//! runs every reader on each. A case fails when a reader panics, when one reader
//! takes over a second, or when the program's heap passes 1 GB. A process that
//! dies (stack overflow, refused allocation) leaves its case number on the last
//! line of standard error. Exit 0: no case failed.

mod cases;
mod heap;
mod readers;
mod source;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ug_mem::{DumpSource, Memory, PageSource};

use crate::cases::Maker;
use crate::source::Damaged;

#[global_allocator]
static HEAP: heap::Counting = heap::Counting;

const SECOND: Duration = Duration::from_secs(1);
const MOST_HEAP: usize = 1_000_000_000;
/// A reader that has not come back by then is taken to hang for good.
const HUNG: Duration = Duration::from_secs(30);

struct Arguments {
    dump: PathBuf,
    profile: PathBuf,
    cases: u64,
    from: u64,
    only: Option<u64>,
    seed: u64,
}

fn arguments() -> Option<Arguments> {
    let mut given = std::env::args().skip(1);
    let mut found = Arguments {
        dump: given.next()?.into(),
        profile: "profiles/x86_64-6.18.66.ugp".into(),
        cases: 2400,
        from: 0,
        only: None,
        seed: 1,
    };
    while let Some(name) = given.next() {
        let value = given.next()?;
        match name.as_str() {
            "--profile" => found.profile = value.into(),
            "--cases" => found.cases = value.parse().ok()?,
            "--from" => found.from = value.parse().ok()?,
            "--only" => found.only = Some(value.parse().ok()?),
            "--seed" => found.seed = value.parse().ok()?,
            _ => return None,
        }
    }
    Some(found)
}

static CASE: AtomicU64 = AtomicU64::new(0);
static BEAT: AtomicU64 = AtomicU64::new(0);

/// Ends the program when one case stands still.
fn watchdog() {
    let mut last = 0;
    let mut since = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(200));
        let beat = BEAT.load(Ordering::Relaxed);
        if beat != last {
            (last, since) = (beat, Instant::now());
        } else if since.elapsed() > HUNG {
            eprintln!("HUNG in case {}", CASE.load(Ordering::Relaxed));
            std::process::exit(86);
        }
    }
}

fn run(a: Arguments) -> Result<bool, Box<dyn std::error::Error>> {
    let base = Arc::new(DumpSource::open(&a.dump)?);
    let size = base.size();
    let maker = Maker::new(base, &a.profile, a.seed)?;
    thread::spawn(watchdog);
    std::panic::set_hook(Box::new(|info| {
        eprintln!("panic in case {}: {info}", CASE.load(Ordering::Relaxed));
    }));
    println!(
        "dump {} bytes, {} pages touched by the readers on the clean copy",
        size,
        maker.touched()
    );

    let (mut failed, mut ran_cases) = (0u64, 0u64);
    let mut kinds: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    let (mut slowest, mut slowest_reader, mut slowest_case) = (Duration::ZERO, "", 0);
    let (mut highest, mut longest_case) = (0, Duration::ZERO);
    let range = match a.only {
        Some(only) => only..only + 1,
        None => a.from..a.cases,
    };
    for number in range {
        CASE.store(number, Ordering::Relaxed);
        BEAT.fetch_add(1, Ordering::Relaxed);
        heap::reset();
        let case = maker.case(number);
        let from = Instant::now();
        let ran = match case.memory {
            Some((changed, size)) => {
                let damaged = Damaged {
                    base: maker.base.clone(),
                    size,
                    changed,
                    seen: None,
                };
                case.profile.map_or_else(Vec::new, |profile| {
                    readers::all(Arc::new(Memory::new(damaged)), profile, &mut || {})
                })
            }
            None => Vec::new(),
        };
        let took = from.elapsed();
        let peak = heap::peak();
        longest_case = longest_case.max(took);
        highest = highest.max(peak);
        ran_cases += 1;
        let tally = kinds.entry(case.kind).or_default();
        tally.0 += 1;
        tally.1 += u64::from(!ran.is_empty() && ran.iter().all(|r| r.answered));
        let mut wrong = Vec::new();
        for r in &ran {
            if r.took > slowest {
                (slowest, slowest_reader, slowest_case) = (r.took, r.name, number);
            }
            if r.panicked {
                wrong.push(format!("{} panicked", r.name));
            }
            if r.took > SECOND {
                wrong.push(format!("{} took {:.2} s", r.name, r.took.as_secs_f64()));
            }
        }
        if peak > MOST_HEAP {
            wrong.push(format!("heap {peak} bytes"));
        }
        if !wrong.is_empty() {
            failed += 1;
            println!("FAIL case {number} ({}): {}", case.kind, wrong.join(", "));
        }
        if a.only.is_some() {
            for r in &ran {
                println!("{:24} {:?} answered={}", r.name, r.took, r.answered);
            }
        }
    }
    println!("\ncases {ran_cases}, failed {failed}");
    for (kind, (made, whole)) in &kinds {
        println!("  {kind:22} {made:5} cases, every reader still answered in {whole}");
    }
    println!(
        "slowest reader {:.3} s ({slowest_reader}, case {slowest_case}); longest case {:.3} s; highest heap {:.1} MB",
        slowest.as_secs_f64(),
        longest_case.as_secs_f64(),
        highest as f64 / 1e6
    );
    Ok(failed == 0)
}

fn main() -> ExitCode {
    let Some(a) = arguments() else {
        eprintln!(
            "usage: ug-damage DUMP [--cases N] [--seed S] [--from N] [--only N] [--profile FILE]"
        );
        return ExitCode::from(2);
    };
    match run(a) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("ug-damage: {error}");
            ExitCode::from(3)
        }
    }
}
