//! Variables the kernel keeps one of for every processor.

use crate::error::KernelError;
use crate::kernel::Kernel;

/// `CONFIG_NR_CPUS` of no x86 kernel is higher.
const MOST: u32 = 8192;

impl Kernel {
    /// The processors the kernel can have.
    pub fn processors(&self) -> Result<u32, KernelError> {
        let address = self.symbol("nr_cpu_ids")?;
        match self.u32(address)? {
            n @ 1..=MOST => Ok(n),
            n => Err(KernelError::Corrupt {
                what: "nr_cpu_ids",
                address,
                why: n.to_string(),
            }),
        }
    }

    /// Where processor `processor` keeps its copy of the variable whose
    /// running address is `variable`.
    pub fn per_cpu(&self, variable: u64, processor: u32) -> Result<u64, KernelError> {
        let offsets = self.symbol("__per_cpu_offset")?;
        let offset = self.u64(offsets + 8 * u64::from(processor))?;
        // As `per_cpu_ptr` does: the offset is added to the symbol's own address.
        Ok(variable.wrapping_add(offset))
    }
}
