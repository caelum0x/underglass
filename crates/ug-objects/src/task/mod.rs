//! Processes and threads, found four ways. A kernel keeps them on a list, in an
//! index of numbers, in the slabs its allocator carved them from and on the
//! queues of its processors; to hide from all four, a task could not run.

mod hidden;
mod runqueue;
mod slab;
mod views;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError, Process};

use crate::flags;
use crate::snapshot::Snapshot;
use crate::steady::{kernel_pointer, steady};

pub use hidden::HiddenProcess;
pub use runqueue::{Processor, processors};

/// The largest process id a 64-bit kernel gives out (`PID_MAX_LIMIT`).
const PIDS: i64 = 1 << 22;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskView {
    /// `init_task.tasks` and each process's list of threads.
    TaskList,
    /// The index of numbers of the first pid namespace: what `/proc` lists.
    PidIndex,
    /// Every `task_struct` in use in the allocator's slabs.
    Slabs,
    /// What the processors run now or will run next.
    RunQueues,
}

impl TaskView {
    pub const ALL: [TaskView; 4] = [
        TaskView::TaskList,
        TaskView::PidIndex,
        TaskView::Slabs,
        TaskView::RunQueues,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TaskView::TaskList => "task-list",
            TaskView::PidIndex => "pid-index",
            TaskView::Slabs => "slabs",
            TaskView::RunQueues => "run-queues",
        }
    }

    pub(crate) fn addresses(self, kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
        steady(kernel, || match self {
            TaskView::TaskList => views::task_list(kernel),
            TaskView::PidIndex => views::pid_index(kernel),
            TaskView::Slabs => slab::tasks(kernel),
            TaskView::RunQueues => runqueue::queued(kernel),
        })
    }
}

/// One `task_struct` as it was at one moment.
#[derive(Debug, Clone, Serialize)]
pub struct Task {
    #[serde(flatten)]
    pub process: Process,
    pub state: u64,
    pub exit_state: u64,
    pub flags: u64,
    /// References to the structure: none once it is free.
    pub usage: u64,
    /// A processor runs it right now.
    pub on_cpu: bool,
    pub cpu: u64,
    /// Nanoseconds after boot at which it was made.
    pub started: u64,
}

impl Task {
    /// The letter `ps` shows.
    pub fn letter(&self) -> char {
        flags::letter(self.state, self.exit_state)
    }

    /// Neither free, nor still being made, nor on its way out: a task that
    /// every view has to know.
    pub fn alive(&self) -> bool {
        self.usage > 0
            && self.usage < 1 << 20
            && self.process.pid > 0
            && self.exit_state == 0
            && self.state & (flags::TASK_DEAD | flags::TASK_NEW) == 0
            && self.flags & flags::PF_EXITING == 0
    }
}

pub fn read_task(kernel: &Kernel, address: u64) -> Result<Task, KernelError> {
    let t = Snapshot::take(kernel, "task_struct", address)?;
    let corrupt = |why: String| KernelError::Corrupt {
        what: "a task",
        address,
        why,
    };
    let pid = t.signed("pid")?;
    let tgid = t.signed("tgid")?;
    if !(0..=PIDS).contains(&pid) || !(0..=PIDS).contains(&tgid) {
        return Err(corrupt(format!("pid {pid} of {tgid}")));
    }
    let parent = t.number("real_parent")?;
    let cred = t.number("real_cred")?;
    if !kernel_pointer(parent) || !kernel_pointer(cred) {
        return Err(corrupt("a parent or credentials that lead nowhere".into()));
    }
    let flags = t.number("flags")?;
    Ok(Task {
        process: Process {
            pid: pid as u32,
            tgid: tgid as u32,
            parent: kernel.object("task_struct", parent)?.number("tgid")? as u32,
            uid: kernel.object("cred", cred)?.number("uid")? as u32,
            command: t.text("comm")?,
            address,
            kernel_thread: flags & flags::PF_KTHREAD != 0,
        },
        state: t.number("__state")?,
        exit_state: t.number("exit_state")?,
        flags,
        usage: t.number("usage")?,
        on_cpu: t.number("on_cpu")? != 0,
        cpu: t.number("thread_info.cpu")?,
        started: t.number("start_boottime")?,
    })
}

/// The tasks one view shows, by pid. An entry that is gone by the time it is
/// read is left out; the idle tasks, which have no number, are too.
pub fn tasks(kernel: &Kernel, view: TaskView) -> Result<Vec<Task>, KernelError> {
    let mut tasks: Vec<Task> = view
        .addresses(kernel)?
        .into_iter()
        .filter_map(|address| read_task(kernel, address).ok())
        .filter(|task| task.process.pid > 0)
        // The slabs hold what was freed and not yet used again, too.
        .filter(|task| view != TaskView::Slabs || task.usage > 0)
        .collect();
    tasks.sort_by_key(|task| (task.process.pid, task.process.address));
    tasks.dedup_by_key(|task| task.process.address);
    Ok(tasks)
}

pub fn processes(kernel: &Kernel, view: TaskView) -> Result<Vec<Process>, KernelError> {
    Ok(tasks(kernel, view)?
        .into_iter()
        .map(|t| t.process)
        .collect())
}

/// The task with this number, by the index `/proc` uses, or else by any view.
pub fn find(kernel: &Kernel, pid: u32) -> Result<Option<Task>, KernelError> {
    for view in [TaskView::PidIndex, TaskView::TaskList, TaskView::Slabs] {
        let found = tasks(kernel, view)?
            .into_iter()
            .find(|t| t.process.pid == pid);
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}
