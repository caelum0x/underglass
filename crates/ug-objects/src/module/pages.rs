//! What the page tables map in a stretch of kernel addresses, and which of it
//! can be executed. A table that is absent takes its whole stretch with it, so
//! the walk costs what is mapped, not what could be.

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

const PRESENT: u64 = 1;
const LARGE: u64 = 1 << 7;
const NO_EXECUTE: u64 = 1 << 63;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
/// Table pages one walk reads: more is a table that points into itself.
const MOST_TABLES: u32 = 1 << 16;

/// Where x86-64 keeps the code of modules and of everything else loaded later
/// (`MODULES_VADDR` to `MODULES_END` with a randomised kernel).
pub const MODULE_SPACE: (u64, u64) = (0xffff_ffff_c000_0000, 0xffff_ffff_ff00_0000);
/// `VMALLOC_SIZE_TB` with four levels of page tables.
pub const VMALLOC_SIZE: u64 = 32 << 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: u64,
    pub end: u64,
}

struct Walk<'k> {
    kernel: &'k Kernel,
    first: u64,
    /// The last address wanted, not the one past it: the top of memory has none.
    last: u64,
    executable_only: bool,
    tables: u32,
    found: Vec<Range>,
}

impl Walk<'_> {
    fn add(&mut self, start: u64, last: u64) {
        let (start, end) = (start.max(self.first), last.min(self.last).saturating_add(1));
        match self.found.last_mut() {
            Some(before) if before.end == start => before.end = end,
            _ => self.found.push(Range { start, end }),
        }
    }

    fn table(&mut self, table: u64, shift: u32, base: u64) -> Result<(), KernelError> {
        self.tables += 1;
        if self.tables > MOST_TABLES {
            return Err(KernelError::Corrupt {
                what: "the page tables",
                address: table,
                why: "they do not end".into(),
            });
        }
        let mut entries = [0; PAGE as usize];
        self.kernel.memory().read(table, &mut entries)?;
        let top = 12 + 9 * u32::from(self.kernel.bases().levels);
        for (index, word) in entries.as_chunks::<8>().0.iter().enumerate() {
            let entry = u64::from_le_bytes(*word);
            if entry & PRESENT == 0 || (self.executable_only && entry & NO_EXECUTE != 0) {
                continue;
            }
            let mut start = base | (index as u64) << shift;
            // The bits above the highest used one repeat it.
            if start >> (top - 1) & 1 != 0 {
                start |= !0 << top;
            }
            let last = start + ((1 << shift) - 1);
            if last < self.first || start > self.last {
                continue;
            }
            let leaf = shift == 12 || ((shift == 30 || shift == 21) && entry & LARGE != 0);
            match leaf {
                true => self.add(start, last),
                false => self.table(entry & ADDRESS, shift - 9, start)?,
            }
        }
        Ok(())
    }
}

/// The mapped ranges from `first` to `end`, lowest first; only the executable
/// ones where `executable_only`.
pub fn mapped(
    kernel: &Kernel,
    (first, end): (u64, u64),
    executable_only: bool,
) -> Result<Vec<Range>, KernelError> {
    let mut walk = Walk {
        kernel,
        first,
        last: end - 1,
        executable_only,
        tables: 0,
        found: Vec::new(),
    };
    let bases = kernel.bases();
    let top = 12 + 9 * u32::from(bases.levels);
    walk.table(bases.page_table, top - 9, 0)?;
    Ok(walk.found)
}

/// Every executable range where code is loaded after boot.
pub fn loaded_code(kernel: &Kernel) -> Result<Vec<Range>, KernelError> {
    let vmalloc = kernel.bases().vmalloc;
    let mut found = Vec::new();
    if vmalloc != 0 {
        found = mapped(kernel, (vmalloc, vmalloc + VMALLOC_SIZE), true)?;
    }
    found.extend(mapped(kernel, MODULE_SPACE, true)?);
    Ok(found)
}
