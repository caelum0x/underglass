//! Why a machine, or one task of it, waits.

mod disk;
mod explain;
mod orc;
mod reason;
mod stack;

use ug_kernel::{Kernel, KernelError};

pub use disk::{Disk, Request, disks};
pub use explain::{Explanation, Waiting, explain};
pub use reason::{Cause, reason};
pub use stack::{Frame, Stack, Unwinder};

/// Seconds since the kernel started, by its tick counter.
pub fn uptime(kernel: &Kernel) -> Result<f64, KernelError> {
    let hz: u64 = kernel
        .profile()
        .config
        .get("CONFIG_HZ")
        .and_then(|hz| hz.parse().ok())
        .filter(|hz| *hz > 0)
        .ok_or_else(|| KernelError::NoField("CONFIG_HZ".into()))?;
    // The counter starts five minutes before it wraps (`INITIAL_JIFFIES`).
    let initial = u64::from((hz as u32).wrapping_mul(300).wrapping_neg());
    let ticks = kernel.u64(kernel.symbol("jiffies_64")?)?;
    Ok(ticks.saturating_sub(initial) as f64 / hz as f64)
}
