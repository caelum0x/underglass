//! The part of `/dev/virtax-control` that Underglass uses: three ioctls that only read.
//!
//! The layouts and numbers are those of virtax's `worker/kernel/zig/abi.zig`
//! (GPL-2.0-only OR MIT, used here under MIT, see THIRD_PARTY_NOTICES.md), ABI version 2.
//! No ioctl that changes a machine, a region or a layer is named in this crate.

#[cfg(target_os = "linux")]
mod control;
mod error;
mod layout;

#[cfg(target_os = "linux")]
pub use control::{Control, DEVICE};
pub use error::AbiError;
pub use layout::{
    Failure, HOLDS, Holds, Listed, MOST_LISTED, NAME_SIZE, Name, PAGE_SIZE, Pages, READ, REGIONS,
    Read, Regions,
};

/// The ABI of the host module these layouts were written against.
pub const ABI_VERSION: u32 = 2;
