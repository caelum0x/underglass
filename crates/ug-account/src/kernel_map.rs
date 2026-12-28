//! What the kernel itself has mapped one page at a time: its page tables
//! walked over the `vmalloc` area and the module area, each frame put to the
//! stack, module or program whose address leads to it.

use std::collections::HashMap;

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;
use ug_objects::module::{self, ModuleView};
use ug_objects::snapshot::{little, offset};
use ug_objects::steady::kernel_pointer;
use ug_objects::task::{self, TaskView};

const PRESENT: u64 = 1;
const LARGE: u64 = 1 << 7;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
/// `VMALLOC_SIZE_TB` of four-level paging.
const VMALLOC: u64 = 32 << 40;
/// The module area of a kernel with KASLR: the upper 1 GiB.
const MODULES: (u64, u64) = (0xffff_ffff_c000_0000, 0xffff_ffff_ff00_0000);
/// `THREAD_SIZE` without KASAN.
pub const STACK: u64 = 16 << 10;
const MOST_TABLES: usize = 1 << 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Area {
    Stack { pid: u32, command: String },
    Module(String),
    Bpf,
    Vmalloc,
}

/// Where the things of the kernel's mapped areas begin.
pub struct Regions {
    stacks: HashMap<u64, (u32, String)>,
    modules: Vec<(u64, u64, String)>,
}

impl Regions {
    pub fn read(kernel: &Kernel) -> Result<Self, KernelError> {
        let mut stacks = HashMap::new();
        let stack = offset(kernel, "task_struct", "stack")?;
        for task in task::tasks(kernel, TaskView::TaskList)? {
            if let Ok(bottom) = kernel.u64(task.process.address + stack)
                && kernel_pointer(bottom)
            {
                stacks.insert(bottom, (task.process.pid, task.process.command));
            }
        }
        let mut modules = Vec::new();
        for found in module::modules(kernel, ModuleView::List)? {
            for (start, length) in module::all_memory(kernel, found.address).unwrap_or_default() {
                modules.push((start, start + length, found.name.clone()));
            }
        }
        modules.sort();
        Ok(Self { stacks, modules })
    }

    /// The task whose kernel stack holds `address`.
    pub fn stack(&self, address: u64) -> Option<(u32, &str, u64)> {
        // Stacks in `vmalloc` are aligned to their size.
        let bottom = address & !(STACK - 1);
        let (pid, command) = self.stacks.get(&bottom)?;
        Some((*pid, command, address - bottom))
    }

    pub fn module(&self, address: u64) -> Option<(&str, u64)> {
        let after = self.modules.partition_point(|m| m.0 <= address);
        let (start, end, name) = self.modules[..after].last()?;
        (address < *end).then(|| (name.as_str(), address - start))
    }
}

pub struct KernelMap {
    frames: HashMap<usize, Area>,
}

struct Walk<'a> {
    kernel: &'a Kernel,
    regions: Regions,
    /// The packs compiled BPF programs stand in.
    packs: Vec<module::Claim>,
    frames: HashMap<usize, Area>,
    left: usize,
}

impl Walk<'_> {
    fn area(&self, address: u64) -> Area {
        if let Some((pid, command, _)) = self.regions.stack(address) {
            return Area::Stack {
                pid,
                command: command.to_owned(),
            };
        }
        if let Some((name, _)) = self.regions.module(address) {
            return Area::Module(name.to_owned());
        }
        if self
            .packs
            .iter()
            .any(|p| (p.start..p.end).contains(&address))
        {
            return Area::Bpf;
        }
        Area::Vmalloc
    }

    fn walk(
        &mut self,
        table: u64,
        shift: u32,
        base: u64,
        range: (u64, u64),
    ) -> Result<(), KernelError> {
        if self.left == 0 {
            return Ok(());
        }
        self.left -= 1;
        let mut bytes = vec![0; PAGE as usize];
        match self.kernel.memory().read(table, &mut bytes) {
            Ok(()) => {}
            Err(ug_mem::MemError::OutOfRange { .. }) => return Ok(()),
            Err(other) => return Err(other.into()),
        }
        for (index, word) in bytes.as_chunks::<8>().0.iter().enumerate() {
            let entry = little(word);
            if entry & PRESENT == 0 {
                continue;
            }
            // The top table's addresses carry the sign of bit 47 or 56.
            let top = 12 + 9 * u32::from(self.kernel.bases().levels) - 1;
            let address = base.wrapping_add((index as u64) << shift);
            let address = ((address << (63 - top)) as i64 >> (63 - top)) as u64;
            let last = address.saturating_add((1u64 << shift) - 1);
            if last < range.0 || address >= range.1 {
                continue;
            }
            if shift == 12 || ((shift == 30 || shift == 21) && entry & LARGE != 0) {
                let length = 1u64 << shift;
                let first = (entry & ADDRESS & !(length - 1)) / PAGE;
                for page in 0..length / PAGE {
                    let area = self.area(address + page * PAGE);
                    self.frames.insert((first + page) as usize, area);
                }
            } else {
                self.walk(entry & ADDRESS, shift - 9, address, range)?;
            }
        }
        Ok(())
    }
}

impl KernelMap {
    pub fn of(&self, frame: usize) -> Option<&Area> {
        self.frames.get(&frame)
    }

    pub fn walk(kernel: &Kernel) -> Result<Self, KernelError> {
        let bases = kernel.bases();
        let mut walk = Walk {
            kernel,
            regions: Regions::read(kernel)?,
            packs: module::packs(kernel).unwrap_or_default(),
            frames: HashMap::new(),
            left: MOST_TABLES,
        };
        let top = 12 + 9 * (u32::from(bases.levels) - 1);
        if bases.vmalloc != 0 {
            let range = (bases.vmalloc, bases.vmalloc.saturating_add(VMALLOC));
            walk.walk(bases.page_table, top, 0, range)?;
        }
        walk.walk(bases.page_table, top, 0, MODULES)?;
        Ok(Self {
            frames: walk.frames,
        })
    }
}
