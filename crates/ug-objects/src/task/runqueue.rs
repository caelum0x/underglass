//! What each processor runs and holds ready. A task that is to get processor
//! time has to stand here, however well it is hidden elsewhere.

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, offset};
use crate::steady::kernel_pointer;

/// `MAX_RT_PRIO`: one list for each real-time priority.
const PRIORITIES: u64 = 100;
const LIST_HEAD: u64 = 16;

/// One processor as its run queue describes it.
#[derive(Debug, Clone, Serialize)]
pub struct Processor {
    pub cpu: u32,
    /// The `task_struct` it runs.
    pub current: u64,
    pub idle: u64,
    pub runnable: u64,
    /// Times it went from one task to another since boot.
    pub switches: u64,
    pub waiting_for_io: u64,
}

fn queue(kernel: &Kernel, cpu: u32) -> Result<u64, KernelError> {
    kernel.per_cpu(kernel.symbol("runqueues")?, cpu)
}

pub fn processors(kernel: &Kernel) -> Result<Vec<Processor>, KernelError> {
    (0..kernel.processors()?)
        .map(|cpu| {
            let rq = Snapshot::take(kernel, "rq", queue(kernel, cpu)?)?;
            Ok(Processor {
                cpu,
                current: rq.number("curr")?,
                idle: rq.number("idle")?,
                runnable: rq.number("nr_running")?,
                switches: rq.number("nr_switches")?,
                waiting_for_io: rq.number("nr_iowait")?,
            })
        })
        .collect()
}

/// The running task of every processor, and what is queued in the fair and the
/// real-time class.
pub fn queued(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let fair = offset(kernel, "task_struct", "se.group_node")?;
    let real_time = offset(kernel, "task_struct", "rt.run_list")?;
    let mut found = Vec::new();
    for processor in processors(kernel)? {
        if processor.current != processor.idle && kernel_pointer(processor.current) {
            found.push(processor.current);
        }
        let rq = queue(kernel, processor.cpu)?;
        let tasks = kernel.object("rq", rq)?.at("cfs_tasks")?;
        for node in links(kernel, tasks)? {
            found.push(node.wrapping_sub(fair));
        }
        let queues = rq + offset(kernel, "rq", "rt.active.queue")?;
        for priority in 0..PRIORITIES {
            for node in links(kernel, queues + priority * LIST_HEAD)? {
                found.push(node.wrapping_sub(real_time));
            }
        }
    }
    Ok(found)
}

/// The nodes of a list of which only the links are wanted.
fn links(kernel: &Kernel, head: u64) -> Result<Vec<u64>, KernelError> {
    const MOST: usize = 1 << 16;
    let mut found = Vec::new();
    let mut node = kernel.u64(head)?;
    // A queue never used is all zeros.
    while node != head && node != 0 {
        if found.len() >= MOST {
            return Err(KernelError::Corrupt {
                what: "a run queue",
                address: head,
                why: "a list that does not end".into(),
            });
        }
        found.push(node);
        node = kernel.u64(node)?;
    }
    Ok(found)
}
