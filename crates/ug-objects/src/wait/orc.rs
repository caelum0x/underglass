//! The unwind tables the kernel was built with (ORC, `arch/x86/kernel/
//! unwind_orc.c`): for every stretch of code, where the caller's stack stands.
//! The kernel reads its own stacks by them; so does this.

use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, offset};
use crate::steady::kernel_pointer;

pub const REG_PREV_SP: u64 = 1;
pub const REG_BP: u64 = 4;
pub const REG_SP: u64 = 5;
pub const REG_BP_INDIRECT: u64 = 8;
pub const REG_SP_INDIRECT: u64 = 9;

pub const TYPE_UNDEFINED: u64 = 0;
pub const TYPE_END_OF_STACK: u64 = 1;
pub const TYPE_CALL: u64 = 2;
pub const TYPE_REGS: u64 = 3;
pub const TYPE_REGS_PARTIAL: u64 = 4;

/// `sizeof(struct orc_entry)`.
const ENTRY: u64 = 6;

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub sp_offset: i64,
    pub bp_offset: i64,
    pub sp_reg: u64,
    pub bp_reg: u64,
    pub kind: u64,
    /// The address it leads to was interrupted, not called from.
    pub signal: bool,
}

/// One pair of tables: the addresses where stretches begin, and their entries.
#[derive(Debug, Clone, Copy)]
pub struct Table {
    addresses: u64,
    entries: u64,
    count: u64,
}

impl Table {
    /// The tables of the kernel image.
    pub fn of_kernel(kernel: &Kernel) -> Result<Self, KernelError> {
        let addresses = kernel.symbol("__start_orc_unwind_ip")?;
        let end = kernel.symbol("__stop_orc_unwind_ip")?;
        Ok(Self {
            addresses,
            entries: kernel.symbol("__start_orc_unwind")?,
            count: end.saturating_sub(addresses) / 4,
        })
    }

    /// The tables of the module whose `struct module` is at `module`.
    pub fn of_module(kernel: &Kernel, module: u64) -> Result<Self, KernelError> {
        let arch = module + offset(kernel, "module", "arch")?;
        let arch = Snapshot::take(kernel, "mod_arch_specific", arch)?;
        Ok(Self {
            addresses: arch.number("orc_unwind_ip")?,
            entries: arch.number("orc_unwind")?,
            count: arch.number("num_orcs")?,
        })
    }

    /// Where the `index`th stretch begins: kept as a distance from the entry itself.
    fn begins(&self, kernel: &Kernel, index: u64) -> Result<u64, KernelError> {
        let at = self.addresses + 4 * index;
        Ok(at.wrapping_add(kernel.u32(at)? as i32 as u64))
    }

    /// The entry for `address`: that of the last stretch beginning at or before it.
    pub fn find(&self, kernel: &Kernel, address: u64) -> Result<Option<Entry>, KernelError> {
        if !kernel_pointer(self.addresses) || self.count == 0 || self.count > 1 << 24 {
            return Ok(None);
        }
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = low + (high - low) / 2;
            match self.begins(kernel, middle)? <= address {
                true => low = middle + 1,
                false => high = middle,
            }
        }
        let Some(index) = low.checked_sub(1) else {
            return Ok(None);
        };
        let entry = Snapshot::take(kernel, "orc_entry", self.entries + ENTRY * index)?;
        Ok(Some(Entry {
            sp_offset: entry.signed("sp_offset")?,
            bp_offset: entry.signed("bp_offset")?,
            sp_reg: entry.number("sp_reg")?,
            bp_reg: entry.number("bp_reg")?,
            kind: entry.number("type")?,
            signal: entry.number("signal")? != 0,
        }))
    }
}
