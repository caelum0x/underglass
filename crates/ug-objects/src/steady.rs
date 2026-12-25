//! Reading a machine that changes under the reader.

use std::thread;
use std::time::Duration;

use ug_kernel::{Kernel, KernelError};

/// Looks taken before a walk that keeps failing is given up.
const LOOKS: u32 = 4;
const BETWEEN: Duration = Duration::from_millis(10);

/// Runs `walk`, and again on a fresh look when it met a pointer that led
/// nowhere or a list that did not end: a change in progress looks like that.
pub fn steady<T>(
    kernel: &Kernel,
    mut walk: impl FnMut() -> Result<T, KernelError>,
) -> Result<T, KernelError> {
    let mut result = walk();
    for look in 1..LOOKS {
        match result {
            Err(KernelError::Corrupt { .. } | KernelError::NotMapped { .. }) => {
                thread::sleep(BETWEEN * look);
                kernel.refresh()?;
                result = walk();
            }
            _ => break,
        }
    }
    result
}

/// Whether an address lies in the half of the address space the kernel has.
/// Null, poison values and user addresses do not.
pub fn kernel_pointer(address: u64) -> bool {
    address >= 0xff00_0000_0000_0000
}
