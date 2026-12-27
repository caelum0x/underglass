//! Reading a machine that changes under the reader.

use std::thread;
use std::time::{Duration, Instant};

use ug_kernel::{Kernel, KernelError};

/// Looks taken before a walk that keeps failing is given up.
const LOOKS: u32 = 4;
const BETWEEN: Duration = Duration::from_millis(10);

/// A walk is not begun again once this much time has gone: a walk of a
/// running machine takes milliseconds, and one that takes longer and still
/// fails is broken memory, which the same walk four times does not mend.
const ENOUGH: Duration = Duration::from_millis(200);

/// Runs `walk`, and again on a fresh look when it met a pointer that led
/// nowhere or a list that did not end: a change in progress looks like that.
pub fn steady<T>(
    kernel: &Kernel,
    walk: impl FnMut() -> Result<T, KernelError>,
) -> Result<T, KernelError> {
    looks(walk, || kernel.refresh())
}

fn looks<T>(
    mut walk: impl FnMut() -> Result<T, KernelError>,
    mut refresh: impl FnMut() -> Result<(), KernelError>,
) -> Result<T, KernelError> {
    let from = Instant::now();
    let mut result = walk();
    for look in 1..LOOKS {
        match result {
            Err(KernelError::Corrupt { .. } | KernelError::NotMapped { .. })
                if from.elapsed() < ENOUGH =>
            {
                thread::sleep(BETWEEN * look);
                refresh()?;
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

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use ug_kernel::KernelError;

    use super::{ENOUGH, LOOKS, looks};

    fn broken() -> Result<(), KernelError> {
        Err(KernelError::NotMapped { address: 1 })
    }

    #[test]
    fn a_fast_walk_is_looked_at_again_and_a_slow_one_is_not() {
        let mut fast = 0;
        let ran = looks(
            || {
                fast += 1;
                broken()
            },
            || Ok(()),
        );
        assert!(ran.is_err());
        assert_eq!(fast, LOOKS);

        let mut slow = 0;
        let ran = looks(
            || {
                slow += 1;
                thread::sleep(ENOUGH + Duration::from_millis(5));
                broken()
            },
            || Ok(()),
        );
        assert!(ran.is_err());
        assert_eq!(slow, 1);
    }
}
