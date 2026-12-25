//! The open device. Every method here only reads: it can be given to a program
//! that must not be able to change a machine.

use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;

use crate::error::AbiError;
use crate::layout::{
    Failure, HOLDS, Holds, Listed, MOST_LISTED, Name, PAGE_SIZE, Pages, READ, REGIONS, Read,
    Regions,
};

/// Where the host module puts its control device (mode 0600, root's).
pub const DEVICE: &str = "/dev/virtax-control";

/// The most runs `holds` asks for before it calls the answer impossible:
/// 64 million runs are a layer of half a terabyte with every other page written.
const MOST_RUNS: usize = 1 << 26;

#[derive(Debug)]
pub struct Control {
    device: OwnedFd,
}

impl Control {
    pub fn open() -> Result<Self, AbiError> {
        Self::open_at(Path::new(DEVICE))
    }

    pub fn open_at(path: &Path) -> Result<Self, AbiError> {
        let file = File::options()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|source| AbiError::Open {
                path: path.display().to_string(),
                source,
            })?;
        Ok(Self {
            device: file.into(),
        })
    }

    /// Every region on this worker: one per running machine, and the ones being made.
    pub fn regions(&self) -> Result<Vec<Listed>, AbiError> {
        let mut all = Vec::new();
        let mut page = vec![Listed::default(); 256];
        loop {
            let mut argument = Regions {
                entries: page.as_mut_ptr() as u64,
                capacity: page.len() as u64,
                from: all.len() as u64,
                count: 0,
                total: 0,
            };
            // SAFETY: `entries` holds `capacity` entries of the layout the request number names.
            unsafe { self.call("regions", REGIONS, &mut argument) }?;
            let count = argument.count as usize;
            if count > page.len().min(MOST_LISTED) {
                return Err(AbiError::Nonsense(format!("{count} regions in one call")));
            }
            all.extend_from_slice(&page[..count]);
            if count == 0 || all.len() as u64 >= argument.total {
                return Ok(all);
            }
        }
    }

    /// The runs of pages a layer holds itself. For a region's own layer: what
    /// the machine wrote since it started or was last captured.
    pub fn holds(&self, layer: &Name) -> Result<Vec<Pages>, AbiError> {
        let mut runs = vec![Pages::default(); 1 << 12];
        loop {
            let mut argument = Holds {
                layer: *layer,
                runs: runs.as_mut_ptr() as u64,
                capacity: runs.len() as u64,
                count: 0,
                failure: 0,
                reserved: 0,
            };
            // SAFETY: `runs` holds `capacity` runs.
            let answer = unsafe { self.call("holds", HOLDS, &mut argument) };
            if let Some(failure) = Failure::from_code(argument.failure) {
                return Err(AbiError::Refused {
                    call: "holds",
                    failure,
                });
            }
            let count = argument.count as usize;
            match answer {
                Ok(()) if count <= runs.len() => {
                    runs.truncate(count);
                    return Ok(runs);
                }
                Err(AbiError::Call { ref source, .. })
                    if source.raw_os_error() != Some(libc::ENOSPC) =>
                {
                    return Err(answer.unwrap_err());
                }
                // Too little room: the machine wrote more. Ask again with what it says, and some.
                _ if count < MOST_RUNS => runs.resize(count + count / 4 + 64, Pages::default()),
                _ => return Err(AbiError::Nonsense(format!("{count} runs in one layer"))),
            }
        }
    }

    /// Fills `into` with the bytes of a region from `from` on, as its machine sees them.
    pub fn read(&self, region: &Name, from: u64, into: &mut [u8]) -> Result<(), AbiError> {
        let size = into.len() as u64;
        if !from.is_multiple_of(PAGE_SIZE) || !size.is_multiple_of(PAGE_SIZE) {
            return Err(AbiError::Unaligned {
                start: from,
                len: size,
            });
        }
        if size == 0 {
            return Ok(());
        }
        // Every other page zero is the most runs there can be.
        let mut zeros = vec![Pages::default(); (size / PAGE_SIZE / 2 + 1) as usize];
        let mut argument = Read {
            region: *region,
            from,
            size,
            buffer: into.as_mut_ptr() as u64,
            zeros: zeros.as_mut_ptr() as u64,
            capacity: zeros.len() as u64,
            count: 0,
            failure: 0,
            reserved: 0,
        };
        // SAFETY: `buffer` holds `size` bytes and `zeros` holds `capacity` runs.
        unsafe { self.call("read", READ, &mut argument) }?;
        if let Some(failure) = Failure::from_code(argument.failure) {
            return Err(AbiError::Refused {
                call: "read",
                failure,
            });
        }
        let count = argument.count as usize;
        if count > zeros.len() {
            return Err(AbiError::Nonsense(format!("{count} runs of zeros")));
        }
        // The module names the zero runs and leaves their bytes as they were.
        for run in &zeros[..count] {
            let start = run.from.checked_sub(from);
            let end = start.and_then(|s| s.checked_add(run.size));
            match (start, end) {
                (Some(start), Some(end)) if end <= size => {
                    into[start as usize..end as usize].fill(0)
                }
                _ => {
                    return Err(AbiError::Nonsense(format!(
                        "zeros at {:#x}+{:#x} outside the read",
                        run.from, run.size
                    )));
                }
            }
        }
        Ok(())
    }

    /// # Safety
    /// `argument` must be the structure the request number was made from, and
    /// every address in it must stay valid for the length the structure says.
    unsafe fn call<T>(
        &self,
        call: &'static str,
        request: u32,
        argument: &mut T,
    ) -> Result<(), AbiError> {
        loop {
            // SAFETY: the caller's promise above.
            let answer = unsafe {
                libc::ioctl(
                    self.device.as_raw_fd(),
                    request as libc::Ioctl,
                    std::ptr::from_mut(argument),
                )
            };
            if answer >= 0 {
                return Ok(());
            }
            let source = io::Error::last_os_error();
            if source.kind() != io::ErrorKind::Interrupted {
                return Err(AbiError::Call { call, source });
            }
        }
    }
}
