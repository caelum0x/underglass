//! What the walkers of processes and modules give, and everything else takes.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Process {
    pub pid: u32,
    /// The thread group: the process a person means.
    pub tgid: u32,
    pub parent: u32,
    pub uid: u32,
    pub command: String,
    /// The running address of its `task_struct`.
    pub address: u64,
    pub kernel_thread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Module {
    pub name: String,
    /// The running address of its `struct module`.
    pub address: u64,
    /// Where its code starts, and how many bytes it has.
    pub text: u64,
    pub text_size: u64,
}
