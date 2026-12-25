//! x86-64 page tables, walked in guest physical memory.

use ug_mem::GuestPhys;

use crate::error::KernelError;

const PRESENT: u64 = 1;
const LARGE: u64 = 1 << 7;
/// Bits 12 to 51 of an entry: the physical address.
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;

/// Where `address` lies in guest physical memory, by the table rooted at
/// `root`. `levels` is 4, or 5 where the kernel turned five-level paging on.
pub fn translate(
    memory: &dyn GuestPhys,
    root: u64,
    levels: u8,
    address: u64,
) -> Result<u64, KernelError> {
    let unmapped = || KernelError::NotMapped { address };
    let top = 12 + 9 * u32::from(levels);
    // Canonical: the bits above the highest used one repeat it.
    let sign = (address as i64) >> (top - 1);
    if sign != 0 && sign != -1 {
        return Err(unmapped());
    }
    let mut table = root & ADDRESS;
    let mut shift = top - 9;
    loop {
        let index = (address >> shift) & 0x1ff;
        let mut entry = [0; 8];
        memory.read(table + index * 8, &mut entry)?;
        let entry = u64::from_le_bytes(entry);
        if entry & PRESENT == 0 {
            return Err(unmapped());
        }
        // Pages of 1 GiB and 2 MiB end the walk early.
        let leaf = shift == 12 || ((shift == 30 || shift == 21) && entry & LARGE != 0);
        if leaf {
            let within = (1u64 << shift) - 1;
            return Ok((entry & ADDRESS & !within) | (address & within));
        }
        table = entry & ADDRESS;
        shift -= 9;
    }
}
