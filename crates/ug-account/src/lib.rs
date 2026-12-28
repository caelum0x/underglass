//! Whose is every page of a guest's memory.
//!
//! virtax charges a fork for the pages it has written, and can say which those
//! are. It cannot say what they hold. This crate can: it reads the guest
//! kernel's own page array, walks every process's page tables and the kernel's
//! own, and follows each cached page to the file it came from. On top of that
//! one census stand the four questions: where the written memory went
//! ([`report`]), what happened between two states ([`diff`]), which machine of
//! a fleet is not like the others ([`fleet`]) and what stands at an address
//! ([`address`]); [`crash`] puts the last one to work on a dead kernel.
//!
//! Nothing runs in the guest. Every number comes out of its memory.

pub mod address;
pub mod census;
pub mod cli;
pub mod crash;
pub mod diff;
mod files;
pub mod fleet;
mod frames;
mod kernel_map;
pub mod report;
mod slabs;
pub mod state;
mod users;

pub use census::{Category, Census, Owner};
