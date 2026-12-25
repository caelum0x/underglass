//! The kernel stack of a task that is not running: what it was doing when it
//! gave up its processor, frame by frame, as `/proc/<pid>/stack` shows it.

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::module::{self, ModuleView};
use crate::snapshot::{Snapshot, offset, size};
use crate::steady::{kernel_pointer, steady};

use super::orc::{self, Entry, Table};

/// `THREAD_SIZE` without KASAN.
const STACK: u64 = 16 << 10;
const FRAMES: usize = 64;
/// Function symbols of one module looked through.
const SYMBOLS: u64 = 1 << 16;
const ELF_SYMBOL: u64 = 24;
const FUNCTION: u8 = 2;

#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    pub address: u64,
    pub function: String,
    pub offset: u64,
    pub module: Option<String>,
    /// Part of the scheduler, which `/proc/<pid>/stack` leaves out.
    pub scheduler: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Stack {
    /// The innermost first.
    pub frames: Vec<Frame>,
    /// The walk reached the bottom of the stack.
    pub complete: bool,
}

/// Names addresses and finds the unwind table for each, with the modules once
/// read.
pub struct Unwinder<'k> {
    kernel: &'k Kernel,
    modules: Vec<ug_kernel::Module>,
    image: Table,
}

impl<'k> Unwinder<'k> {
    pub fn new(kernel: &'k Kernel) -> Result<Self, KernelError> {
        Ok(Self {
            kernel,
            modules: module::modules(kernel, ModuleView::List)?,
            image: Table::of_kernel(kernel)?,
        })
    }

    fn module(&self, address: u64) -> Option<&ug_kernel::Module> {
        let holds = |m: &&ug_kernel::Module| (m.text..m.text + m.text_size).contains(&address);
        self.modules.iter().find(holds)
    }

    /// The function of a module that `address` lies in, by the module's own
    /// symbol table.
    fn module_symbol(
        &self,
        module: u64,
        address: u64,
    ) -> Result<Option<(String, u64)>, KernelError> {
        let at = self.kernel.object("module", module)?.number("kallsyms")?;
        let tables = Snapshot::take(self.kernel, "mod_kallsyms", at)?;
        let (symbols, strings) = (tables.number("symtab")?, tables.number("strtab")?);
        let count = tables.number("num_symtab")?.min(SYMBOLS);
        let all = self.kernel.bytes(symbols, (count * ELF_SYMBOL) as usize)?;
        for symbol in all.as_chunks::<{ ELF_SYMBOL as usize }>().0 {
            let word = |at: usize| crate::snapshot::little(&symbol[at..at + 8]);
            let (start, length) = (word(8), word(16));
            if symbol[4] & 0xf == FUNCTION && (start..start + length).contains(&address) {
                let name = strings + crate::snapshot::little(&symbol[..4]);
                return Ok(Some((self.kernel.text(name, 128)?, address - start)));
            }
        }
        Ok(None)
    }

    pub fn frame(&self, address: u64) -> Frame {
        let kernel = self.kernel;
        let scheduler = match (
            kernel.symbol("__sched_text_start"),
            kernel.symbol("__sched_text_end"),
        ) {
            (Ok(start), Ok(end)) => (start..end).contains(&address),
            _ => false,
        };
        let module = self.module(address);
        let found = match module {
            Some(m) => self.module_symbol(m.address, address).ok().flatten(),
            None => kernel
                .symbol_at(address)
                .map(|(name, offset)| (name.to_owned(), offset)),
        };
        let (function, offset) = found.unwrap_or_else(|| (format!("{address:#x}"), 0));
        Frame {
            address,
            function,
            offset,
            module: module.map(|m| m.name.clone()),
            scheduler,
        }
    }

    fn entry(&self, address: u64) -> Result<Option<Entry>, KernelError> {
        match self.module(address) {
            Some(m) => Table::of_module(self.kernel, m.address)?.find(self.kernel, address),
            None if self.kernel.is_text(address) => self.image.find(self.kernel, address),
            None => Ok(None),
        }
    }

    /// Walks from the frame `__switch_to_asm` left when the task went to sleep.
    fn walk(&self, task: u64) -> Result<Stack, KernelError> {
        let kernel = self.kernel;
        let t = Snapshot::take(kernel, "task_struct", task)?;
        let bottom = t.number("stack")?;
        let held = bottom..bottom.saturating_add(STACK);
        let mut sp = t.number("thread.sp")?;
        let mut stack = Stack::default();
        if !kernel_pointer(bottom) || !held.contains(&sp) {
            return Ok(stack);
        }
        let left = Snapshot::take(kernel, "inactive_task_frame", sp)?;
        let (mut ip, mut bp) = (left.number("ret_addr")?, left.number("bp")?);
        let mut interrupted = Some(ip) == kernel.symbol("ret_from_fork_asm").ok();
        sp += size(kernel, "inactive_task_frame")?;
        let regs_ip = offset(kernel, "pt_regs", "ip")?;
        while stack.frames.len() < FRAMES {
            stack.frames.push(self.frame(ip));
            // A return address follows the call it belongs to.
            let Some(entry) = self.entry(ip - u64::from(!interrupted))? else {
                break;
            };
            if entry.kind == orc::TYPE_END_OF_STACK {
                stack.complete = true;
                break;
            }
            let shift = |base: u64, by: i64| base.wrapping_add(by as u64);
            let previous = match entry.sp_reg {
                orc::REG_SP => shift(sp, entry.sp_offset),
                orc::REG_BP => shift(bp, entry.sp_offset),
                orc::REG_SP_INDIRECT => shift(kernel.u64(sp)?, entry.sp_offset),
                orc::REG_BP_INDIRECT => kernel.u64(shift(bp, entry.sp_offset))?,
                _ => break,
            };
            let (next_ip, next_sp) = match entry.kind {
                orc::TYPE_CALL => (kernel.u64(previous.wrapping_sub(8))?, previous),
                orc::TYPE_REGS | orc::TYPE_REGS_PARTIAL => {
                    let base = match entry.kind {
                        orc::TYPE_REGS => previous,
                        // Only what the processor itself pushed is there.
                        _ => previous.wrapping_sub(regs_ip),
                    };
                    let regs = Snapshot::take(kernel, "pt_regs", base)?;
                    (regs.number("ip")?, regs.number("sp")?)
                }
                orc::TYPE_UNDEFINED => break,
                _ => break,
            };
            bp = match entry.bp_reg {
                orc::REG_PREV_SP => kernel.u64(shift(previous, entry.bp_offset))?,
                orc::REG_BP => kernel.u64(shift(bp, entry.bp_offset))?,
                _ => bp,
            };
            // Code of a user program: the call into the kernel was the bottom.
            if !kernel_pointer(next_ip) {
                stack.complete = true;
                break;
            }
            // A stack only unwinds upwards, and stays on its own pages.
            if next_sp <= sp || next_sp > held.end {
                break;
            }
            interrupted = entry.signal;
            (ip, sp) = (next_ip, next_sp);
        }
        Ok(stack)
    }

    /// The stack of the task at `task`; empty for one a processor runs now,
    /// whose registers are in the processor and not in memory.
    pub fn stack(&self, task: u64) -> Result<Stack, KernelError> {
        steady(self.kernel, || {
            let on = self.kernel.object("task_struct", task)?.number("on_cpu")?;
            match on {
                0 => self.walk(task),
                _ => Ok(Stack::default()),
            }
        })
    }
}
