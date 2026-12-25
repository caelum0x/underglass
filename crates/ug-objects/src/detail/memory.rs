//! A process's own memory, read by walking its own page tables.

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

use crate::snapshot::Snapshot;
use crate::steady::kernel_pointer;

/// The most of a command line that is read.
const LONGEST: u64 = 4096;

/// The address space of one process.
pub struct UserSpace<'k> {
    kernel: &'k Kernel,
    /// Guest physical address of its top page table.
    table: u64,
}

impl<'k> UserSpace<'k> {
    pub fn of(kernel: &'k Kernel, mm: u64) -> Result<Self, KernelError> {
        let pgd = kernel.object("mm_struct", mm)?.number("pgd")?;
        if !kernel_pointer(pgd) {
            return Err(KernelError::NotMapped { address: pgd });
        }
        Ok(Self {
            kernel,
            table: kernel.translate(pgd)?,
        })
    }

    /// Whether the page of `address` is in memory.
    pub fn present(&self, address: u64) -> bool {
        self.kernel.translate_in(self.table, address).is_ok()
    }

    /// The bytes from `address` on, up to the first page that is not in memory.
    pub fn bytes(&self, address: u64, length: u64) -> Result<Vec<u8>, KernelError> {
        let mut bytes = Vec::new();
        while (bytes.len() as u64) < length {
            let at = address.wrapping_add(bytes.len() as u64);
            let take = (PAGE - at % PAGE).min(length - bytes.len() as u64) as usize;
            let physical = match self.kernel.translate_in(self.table, at) {
                Ok(physical) => physical,
                Err(error) if bytes.is_empty() => return Err(error),
                Err(_) => break,
            };
            let start = bytes.len();
            bytes.resize(start + take, 0);
            self.kernel.memory().read(physical, &mut bytes[start..])?;
        }
        Ok(bytes)
    }
}

/// The arguments the program was started with, as it holds them now.
pub fn command_line(kernel: &Kernel, mm: u64) -> Result<String, KernelError> {
    let m = Snapshot::take(kernel, "mm_struct", mm)?;
    let (start, end) = (m.number("arg_start")?, m.number("arg_end")?);
    let length = end.saturating_sub(start).min(LONGEST);
    let mut bytes = UserSpace::of(kernel, mm)?.bytes(start, length)?;
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    for byte in &mut bytes {
        if *byte == 0 {
            *byte = b' ';
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
