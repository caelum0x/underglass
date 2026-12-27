//! A running Linux kernel rebuilt from its physical memory and a profile of
//! the one image it was started from. Nothing runs inside the machine and
//! nothing it says about itself is trusted: every walk is bounded, and a
//! pointer that leads nowhere is an error with its address, never a panic.

mod console;
mod error;
mod finding;
mod identity;
mod kernel;
mod list;
mod lives;
mod locate;
mod log;
mod model;
mod object;
pub mod paging;
mod percpu;
mod xarray;

pub use console::{Console, Port, read_console};
pub use error::KernelError;
pub use finding::{Check, Finding, Kind, confirmed};
pub use identity::{Identity, identity};
pub use kernel::Kernel;
pub use lives::last_words;
pub use locate::Bases;
pub use log::{Log, Record, read_log};
pub use model::{Module, Process};
pub use object::Object;
