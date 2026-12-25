//! Guest physical memory, read from outside the guest.
//!
//! Three sources give pages: a live virtax region ([`virtax`], Linux only), a
//! fork seen as its own layer over the parent it shares with its siblings
//! ([`ForkSource`]), and a flat dump file ([`DumpSource`]). [`Memory`] puts one
//! page cache and one set of counters over any of them; everything above this
//! crate reads through [`GuestPhys`].

mod cache;
mod dump;
mod error;
mod fork;
mod map;
mod memory;
mod region;
mod run;
mod source;
#[cfg(target_os = "linux")]
pub mod virtax;

pub use dump::{DumpSource, DumpSummary, write_dump};
pub use error::MemError;
pub use fork::{ForkSource, Parent, ParentStats};
pub use map::{PhysMap, Stretch};
pub use memory::{GuestPhys, Memory, Stats};
pub use region::{Region, pick};
pub use run::{Run, RunSet};
pub use source::PageSource;

/// The page of an x86-64 guest and of the host module.
pub const PAGE: u64 = 4096;
