//! The two views the kernel itself walks: its list of tasks and its index of
//! process numbers.

use ug_kernel::{Kernel, KernelError};

use crate::snapshot::offset;
use crate::steady::kernel_pointer;

/// `PIDTYPE_PID`: the list of a `struct pid` that holds the task itself.
const ITSELF: u64 = 0;
const HLIST_HEAD: u64 = 8;

/// Every process on `init_task.tasks`, and every thread of each.
pub fn task_list(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let head = kernel.global("init_task", "task_struct")?.at("tasks")?;
    let mut found = Vec::new();
    for leader in kernel.list(head, "task_struct", "tasks")? {
        let signal = leader.number("signal")?;
        // A process that is ending has let its threads go already.
        if !kernel_pointer(signal) {
            continue;
        }
        let threads = kernel.object("signal_struct", signal)?.at("thread_head")?;
        for thread in kernel.list(threads, "task_struct", "thread_node")? {
            found.push(thread.address());
        }
    }
    Ok(found)
}

/// Every task with a number in the first pid namespace, which has one for
/// every task of every namespace.
pub fn pid_index(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let index = kernel.global("init_pid_ns", "pid_namespace")?.at("idr")?;
    let links = offset(kernel, "task_struct", "pid_links")?;
    let mut found = Vec::new();
    for (_, pid) in kernel.idr(index)? {
        if !kernel_pointer(pid) {
            continue;
        }
        let head = kernel.object("pid", pid)?.at("tasks")? + ITSELF * HLIST_HEAD;
        let first = kernel.u64(head)?;
        // A number held for a group or a session has no task of its own.
        if kernel_pointer(first) {
            found.push(first.wrapping_sub(links));
        }
    }
    Ok(found)
}
