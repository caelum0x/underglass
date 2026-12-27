//! What a silent machine is waiting for, said in sentences. Two looks a moment
//! apart tell a task that is stuck from one that passes through a wait, and the
//! disks' unanswered requests tell whether the host owes the machine anything.

use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError, last_words};

use crate::snapshot::offset;
use crate::task::{self, Task, TaskView};

use super::disk::{Disk, disks};
use super::reason::{Cause, reason};
use super::stack::Unwinder;
use super::uptime;

/// Between the two looks: far longer than a healthy disk takes to answer.
const BETWEEN: Duration = Duration::from_secs(1);
/// A request or a wait younger than this is ordinary work.
const PATIENCE: f64 = 1.0;
/// Blocked tasks shown with their stacks.
const SHOWN: usize = 24;
/// A kernel younger than this is said to have just started.
const RECENT: f64 = 600.0;

#[derive(Debug, Clone, Serialize)]
pub struct Waiting {
    pub pid: u32,
    /// The process this thread belongs to.
    pub tgid: u32,
    pub command: String,
    pub state: char,
    pub cause: Cause,
    /// What it waits for, as words that follow "waits for".
    pub waits_for: String,
    /// How long it has not run.
    pub seconds: Option<f64>,
    /// The functions it sleeps in, the innermost first.
    pub stack: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Explanation {
    /// The answer, in sentences.
    pub answer: Vec<String>,
    pub uptime_seconds: f64,
    /// Times the processors changed task between the two looks; none for a dump.
    pub switches: Option<u64>,
    /// Process 1: what the machine as a whole depends on.
    pub init: Option<Waiting>,
    /// Tasks that cannot be woken by a signal and stayed so.
    pub blocked: Vec<Waiting>,
    pub disks: Vec<Disk>,
}

/// What a look remembers of a task to know whether it ran since.
fn ran(kernel: &Kernel, task: &Task) -> Result<u64, KernelError> {
    let at = task.process.address;
    let by_choice = kernel.u64(at + offset(kernel, "task_struct", "nvcsw")?)?;
    let pushed_off = kernel.u64(at + offset(kernel, "task_struct", "nivcsw")?)?;
    Ok(by_choice + pushed_off)
}

fn waiting(kernel: &Kernel, unwinder: &Unwinder<'_>, task: &Task, now: f64) -> Waiting {
    let stack = unwinder.stack(task.process.address).unwrap_or_default();
    let functions: Vec<&str> = stack.frames.iter().map(|f| f.function.as_str()).collect();
    let (cause, waits_for) = match task.on_cpu {
        true => (
            Cause::Running,
            "nothing: a processor runs it now".to_owned(),
        ),
        false => reason(&functions),
    };
    let since = offset(kernel, "task_struct", "sched_info.last_arrival")
        .and_then(|at| kernel.u64(task.process.address + at))
        .ok()
        .filter(|ns| *ns > 0)
        .map(|ns| (now - ns as f64 / 1e9).max(0.0));
    Waiting {
        pid: task.process.pid,
        tgid: task.process.tgid,
        command: task.process.command.clone(),
        state: task.letter(),
        cause,
        waits_for,
        seconds: since,
        stack: stack
            .frames
            .iter()
            .map(|f| format!("{}+{:#x}", f.function, f.offset))
            .collect(),
    }
}

/// `12 s`, `3 min`.
fn span(seconds: f64) -> String {
    match seconds {
        s if s < 120.0 => format!("{s:.0} s"),
        s => format!("{:.0} min", s / 60.0),
    }
}

fn count(number: usize, one: &str) -> String {
    format!("{number} {one}{}", if number == 1 { "" } else { "s" })
}

/// The longest wait among `tasks`.
fn longest(tasks: &[&Waiting]) -> Option<f64> {
    tasks.iter().filter_map(|w| w.seconds).reduce(f64::max)
}

/// What is said of a panicked kernel. What its tasks wait for is beside the
/// point: it runs nothing. `panic_timeout` tells whether it restarts by itself.
fn panicked(why: &str, restarts_after: Option<i32>) -> Vec<String> {
    let mut said = vec![format!("This machine's kernel has panicked: {why}.")];
    match restarts_after {
        Some(0) => said.push(
            "It is set not to restart by itself (kernel.panic=0): it stays like this.".to_owned(),
        ),
        Some(seconds) => said.push(format!(
            "It is set to restart after a panic (kernel.panic={seconds}): what is read here is what the kernel that died left in memory."
        )),
        None => {}
    }
    said
}

/// What a kernel that started a short while ago says of it: a machine that was
/// silent a moment ago and answers now has often restarted.
fn since_start(uptime: f64, earlier_panic: Option<&str>) -> Vec<String> {
    let mut said = Vec::new();
    if uptime < RECENT {
        said.push(format!("Its kernel started {} ago.", span(uptime)));
    }
    if let Some(why) = earlier_panic {
        said.push(format!(
            "Before that, a kernel in this machine's memory panicked: {why}."
        ));
    }
    said
}

/// The sentences, from what was seen.
fn answer(
    init: Option<&Waiting>,
    blocked: &[Waiting],
    disks: &[Disk],
    switches: Option<u64>,
) -> Vec<String> {
    let mut said = Vec::new();
    let on_disk: Vec<&Waiting> = blocked.iter().filter(|w| w.cause == Cause::Disk).collect();
    let owed: Vec<(&str, usize, f64)> = disks
        .iter()
        .filter_map(|disk| {
            let old: Vec<f64> = disk
                .unanswered
                .iter()
                .filter_map(|r| r.waited_seconds)
                .filter(|s| *s >= PATIENCE)
                .collect();
            let oldest = old.iter().copied().reduce(f64::max)?;
            Some((disk.name.as_str(), old.len(), oldest))
        })
        .collect();
    let stuck = !on_disk.is_empty() || !owed.is_empty();
    if stuck {
        said.push("This machine is waiting for its disk.".to_owned());
    }
    for (name, requests, oldest) in &owed {
        said.push(format!(
            "The host has not answered {} to {name}, the oldest for {}.",
            count(*requests, "request"),
            span(*oldest),
        ));
    }
    if !on_disk.is_empty() {
        let for_long =
            longest(&on_disk).map_or(String::new(), |s| format!(", the longest for {}", span(s)));
        let names: Vec<String> = on_disk
            .iter()
            .take(4)
            .map(|w| format!("{} ({})", w.command, w.pid))
            .collect();
        said.push(format!(
            "{} blocked on it{for_long}: {}.",
            count(on_disk.len(), "task"),
            names.join(", "),
        ));
    }
    let others = blocked.len() - on_disk.len();
    if others > 0 {
        let mut causes: BTreeMap<&str, usize> = BTreeMap::new();
        for w in blocked.iter().filter(|w| w.cause != Cause::Disk) {
            *causes.entry(w.waits_for.as_str()).or_default() += 1;
        }
        for (words, number) in causes {
            let verb = if number == 1 { "waits" } else { "wait" };
            said.push(format!(
                "{} {verb} for {words} and cannot be interrupted.",
                count(number, "task")
            ));
        }
    }
    let init_stuck = blocked.iter().find(|w| w.tgid == 1 && w.pid != 1);
    if let Some(thread) = init_stuck {
        said.push(format!(
            "Its init (pid 1) is stuck in it: its thread {} ({}) waits for {}.",
            thread.command, thread.pid, thread.waits_for,
        ));
    } else if let Some(init) = init {
        let how = match init.state {
            'D' => "is blocked and waits for",
            'R' => "runs or is ready to; it waits for",
            _ => "sleeps, waiting for",
        };
        said.push(format!(
            "Its init ({}, pid 1) {how} {}.",
            init.command, init.waits_for
        ));
    }
    if !stuck && blocked.is_empty() {
        said.insert(
            0,
            "Nothing in this machine is stuck: every task that sleeps can be woken.".to_owned(),
        );
    }
    if switches == Some(0) {
        said.push(
            "No processor changed task between the two looks: the machine is idle, or its processors are not run."
                .to_owned(),
        );
    }
    said
}

/// `live` where the memory is of a running machine, so that a second look can
/// show what did not move.
pub fn explain(kernel: &Kernel, live: bool) -> Result<Explanation, KernelError> {
    // A log that cannot be read says nothing, and the tasks are still explained.
    let Some(why) = last_words(kernel).ok().flatten() else {
        return look_at(kernel, live);
    };
    let restarts_after = kernel
        .symbol("panic_timeout")
        .and_then(|at| kernel.u32(at))
        .ok()
        .map(|seconds| seconds as i32);
    // Nothing is walked: a dead kernel runs no task, and its memory may be in
    // use by the next one already.
    Ok(Explanation {
        answer: panicked(&why, restarts_after),
        uptime_seconds: uptime(kernel).unwrap_or(0.0),
        switches: None,
        init: None,
        blocked: Vec::new(),
        disks: Vec::new(),
    })
}

fn look_at(kernel: &Kernel, live: bool) -> Result<Explanation, KernelError> {
    let look = || -> Result<(Vec<Task>, u64), KernelError> {
        let switches = task::processors(kernel)?.iter().map(|p| p.switches).sum();
        Ok((task::tasks(kernel, TaskView::TaskList)?, switches))
    };
    let (first, before) = look()?;
    let mut earlier = BTreeMap::new();
    for task in &first {
        earlier.insert(task.process.address, ran(kernel, task).ok());
    }
    if live {
        thread::sleep(BETWEEN);
        kernel.refresh()?;
    }
    let (second, after) = look()?;
    let now = uptime(kernel)?;
    let unwinder = Unwinder::new(kernel)?;
    let stayed =
        |task: &&Task| !live || earlier.get(&task.process.address) == Some(&ran(kernel, task).ok());
    let mut blocked: Vec<Waiting> = second
        .iter()
        .filter(|task| task.letter() == 'D')
        .filter(stayed)
        .map(|task| waiting(kernel, &unwinder, task, now))
        .collect();
    // The disk first, and the longest waits first.
    blocked.sort_by(|a, b| {
        (a.cause, b.seconds.unwrap_or(0.0))
            .partial_cmp(&(b.cause, a.seconds.unwrap_or(0.0)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let init = second
        .iter()
        .find(|task| task.process.pid == 1)
        .map(|task| waiting(kernel, &unwinder, task, now));
    let disks = disks(kernel)?;
    let switches = live.then(|| after.saturating_sub(before));
    let mut answer = answer(init.as_ref(), &blocked, &disks, switches);
    answer.extend(since_start(now, kernel.earlier_panic()));
    blocked.truncate(SHOWN);
    Ok(Explanation {
        answer,
        uptime_seconds: now,
        switches,
        init,
        blocked,
        disks,
    })
}
