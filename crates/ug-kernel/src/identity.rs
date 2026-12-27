//! Who a machine says it is, read from its kernel.

use serde::Serialize;

use crate::error::KernelError;
use crate::kernel::Kernel;

#[derive(Debug, Clone, Serialize)]
pub struct Identity {
    pub release: String,
    pub hostname: String,
    pub processors: u32,
    pub memory_bytes: u64,
    /// Since the kernel started; a machine started from a point goes on
    /// counting from the point's.
    pub uptime_seconds: Option<u64>,
    pub command_line: String,
}

/// The kernel's clock starts five minutes before it wraps, so that the wrap
/// is met early (`INITIAL_JIFFIES`).
fn uptime(jiffies: u64, hz: u64) -> Option<u64> {
    let initial = u64::from((hz as u32).wrapping_mul(300).wrapping_neg());
    jiffies.checked_sub(initial)?.checked_div(hz)
}

/// Seconds since this kernel started; none where the profile has no `HZ` or
/// the counter is not one a kernel could hold.
pub(crate) fn uptime_of(kernel: &Kernel) -> Result<Option<u64>, KernelError> {
    let hz = kernel.profile().config.get("CONFIG_HZ");
    match hz.and_then(|hz| hz.parse().ok()) {
        Some(hz) => Ok(uptime(kernel.u64(kernel.symbol("jiffies_64")?)?, hz)),
        None => Ok(None),
    }
}

pub fn identity(kernel: &Kernel) -> Result<Identity, KernelError> {
    let uts = kernel
        .global("init_uts_ns", "uts_namespace")?
        .member("name")?;
    let memory = kernel.u64(kernel.symbol("_totalram_pages")?)?;
    let uptime_seconds = uptime_of(kernel)?;
    let command_line = kernel.u64(kernel.symbol("saved_command_line")?)?;
    Ok(Identity {
        release: uts.text("release")?,
        hostname: uts.text("nodename")?,
        processors: kernel.processors()?,
        memory_bytes: memory.saturating_mul(ug_mem::PAGE),
        uptime_seconds,
        command_line: kernel.text(command_line, 2048)?,
    })
}
