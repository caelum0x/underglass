//! What runs inside a machine, read from outside: processes by four
//! independent views, what each one holds open and maps, modules and every
//! page of executable memory, BPF programs, and why a task waits.
//!
//! The machine runs while it is read. Every walk is bounded, a walk that meets
//! a structure in the middle of a change is done again, and a finding counts
//! only when a second look shows it too (`ug_kernel::confirmed`).

pub mod bpf;
pub mod cli;
pub mod detail;
mod flags;
pub mod module;
pub mod snapshot;
pub mod steady;
pub mod task;
pub mod wait;

use ug_kernel::Check;

pub use module::{ModuleView, modules};
pub use task::{TaskView, processes};

/// Hidden processes, hidden modules and code nobody owns.
pub fn checks() -> Vec<Box<dyn Check>> {
    vec![
        Box::new(task::HiddenProcess),
        Box::new(module::HiddenModule),
        Box::new(module::UnownedCode),
    ]
}
