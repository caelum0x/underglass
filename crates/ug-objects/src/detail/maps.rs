//! What a process has mapped: the tree its `mm` keeps the ranges in (a maple
//! tree, `lib/maple_tree.c`), and for memory that can be executed, how much of
//! it is really there.

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

use crate::snapshot::{Snapshot, little, offset, variant};
use crate::steady::{kernel_pointer, steady};

use super::memory::UserSpace;
use super::path::{self, Root};

const READ: u64 = 0x1;
const WRITE: u64 = 0x2;
const EXEC: u64 = 0x4;
/// `VM_MAYSHARE`: what `/proc` shows as `s`, a read-only shared file among them.
const SHARED: u64 = 0x80;

/// Ranges one process has: `vm.max_map_count` is 65530.
const MOST: usize = 1 << 17;
const DEEPEST: u32 = 16;
/// Nodes of one tree: a leaf holds up to 16 ranges. A node that leads back to
/// itself reaches this long before the depth alone would end the walk.
const MOST_NODES: usize = 1 << 15;
/// Pages of one range looked at for being present.
const PAGES_PROBED: u64 = 4096;

#[derive(Debug, Clone, Serialize)]
pub struct Mapping {
    pub start: u64,
    pub end: u64,
    /// As `/proc/<pid>/maps` writes them: `r-xp`.
    pub permissions: String,
    /// Into the file, in bytes; 0 for memory with no file.
    pub offset: u64,
    /// The mapped file, or `[heap]`, `[stack]`, `[vdso]` and the like.
    pub name: Option<String>,
    /// Executable memory that came from no file: a program wrote it there.
    pub anonymous_code: bool,
    /// For executable memory: pages of it that are in memory now.
    pub present_pages: Option<u64>,
}

/// One node of the tree: `range64` nodes (and leaves) have 16 slots, `arange64`
/// nodes 10, and each slot but the last has a pivot, the highest index in it.
struct Walk<'k> {
    kernel: &'k Kernel,
    leaf: u64,
    arange: u64,
    found: Vec<u64>,
    nodes: usize,
}

impl Walk<'_> {
    fn node(&mut self, entry: u64, max: u64, depth: u32) -> Result<(), KernelError> {
        let address = entry & !0xff;
        let shape = (entry >> 3) & 0xf;
        let broken = |why| KernelError::Corrupt {
            what: "a maple tree",
            address,
            why,
        };
        self.nodes += 1;
        if depth > DEEPEST
            || self.nodes > MOST_NODES
            || self.found.len() > MOST
            || !kernel_pointer(address)
        {
            return Err(broken(format!("node {entry:#x} at depth {depth}")));
        }
        let structure = match shape == self.arange {
            true => "maple_arange_64",
            false => "maple_range_64",
        };
        let node = Snapshot::take(self.kernel, structure, address)?;
        let pivots: Vec<u64> = node.bytes("pivot")?.chunks(8).map(little).collect();
        let slots: Vec<u64> = node.bytes("slot")?.chunks(8).map(little).collect();
        let recorded = node.number("meta.end")? as usize;
        // `ma_data_end`: the last slot in use.
        let last = slots.len() - 1;
        let end = match pivots.get(last.saturating_sub(1)) {
            _ if shape == self.arange => recorded,
            Some(0) => recorded,
            Some(pivot) if *pivot == max => last - 1,
            _ => last,
        };
        for (index, slot) in slots.iter().enumerate().take(end + 1) {
            if *slot == 0 {
                continue;
            }
            let highest = pivots.get(index).copied().filter(|p| *p != 0);
            match shape == self.leaf {
                true => self.found.push(*slot),
                false => self.node(*slot, highest.unwrap_or(max), depth + 1)?,
            }
        }
        Ok(())
    }
}

/// The addresses of the `vm_area_struct`s in the tree at `tree`.
fn areas(kernel: &Kernel, tree: u64) -> Result<Vec<u64>, KernelError> {
    let root = kernel.object("maple_tree", tree)?.number("ma_root")?;
    let mut walk = Walk {
        kernel,
        leaf: variant(kernel, "maple_type", "maple_leaf_64")?,
        arange: variant(kernel, "maple_type", "maple_arange_64")?,
        found: Vec::new(),
        nodes: 0,
    };
    // A tree of one entry at index 0 holds it in the root itself.
    match root & 3 == 2 && root > 4096 {
        true => walk.node(root, u64::MAX, 0)?,
        false if root != 0 => walk.found.push(root),
        false => {}
    }
    Ok(walk.found)
}

struct Space<'k> {
    kernel: &'k Kernel,
    mm: Snapshot<'k>,
    pages: UserSpace<'k>,
    root: Option<Root>,
}

impl Space<'_> {
    /// The names `/proc` gives ranges that have no file.
    fn special(
        &self,
        area: &Snapshot<'_>,
        start: u64,
        end: u64,
    ) -> Result<Option<String>, KernelError> {
        let operations = area.number("vm_ops")?;
        if operations == self.kernel.symbol("special_mapping_vmops")? {
            let mapping = area.number("vm_private_data")?;
            let name = self
                .kernel
                .object("vm_special_mapping", mapping)?
                .number("name")?;
            return Ok(Some(self.kernel.text(name, 32)?));
        }
        let heap = start < self.mm.number("brk")? && end > self.mm.number("start_brk")?;
        let stack_at = self.mm.number("start_stack")?;
        Ok(match () {
            () if heap => Some("[heap]".into()),
            () if start <= stack_at && stack_at <= end => Some("[stack]".into()),
            () => None,
        })
    }

    fn mapping(&self, address: u64) -> Result<Option<Mapping>, KernelError> {
        let area = Snapshot::take(self.kernel, "vm_area_struct", address)?;
        let (start, end) = (area.number("vm_start")?, area.number("vm_end")?);
        // A slot can still hold a range that was freed meanwhile.
        if area.number("vm_mm")? != self.mm.address() || start >= end || start % PAGE != 0 {
            return Ok(None);
        }
        let flags = area.number("vm_flags")?;
        let file = area.number("vm_file")?;
        let letter = |bit, letter| if flags & bit != 0 { letter } else { '-' };
        let permissions = [
            letter(READ, 'r'),
            letter(WRITE, 'w'),
            letter(EXEC, 'x'),
            if flags & SHARED != 0 { 's' } else { 'p' },
        ];
        let (name, offset) = match kernel_pointer(file) {
            true => {
                let name = path::of_file(self.kernel, file, self.root)?;
                (Some(name), area.number("vm_pgoff")?.saturating_mul(PAGE))
            }
            false => (self.special(&area, start, end)?, 0),
        };
        let code = flags & EXEC != 0;
        let present = code.then(|| {
            let pages = ((end - start) / PAGE).min(PAGES_PROBED);
            (0..pages)
                .filter(|page| self.pages.present(start + page * PAGE))
                .count() as u64
        });
        Ok(Some(Mapping {
            start,
            end,
            permissions: permissions.iter().collect(),
            offset,
            // The kernel's own pages ([vdso]) are no program's writing.
            anonymous_code: code
                && !kernel_pointer(file)
                && !name.as_deref().is_some_and(|n| n.starts_with("[v")),
            name,
            present_pages: present,
        }))
    }
}

/// The ranges of the address space of the task at `address`, lowest first.
pub fn mappings(kernel: &Kernel, address: u64) -> Result<Vec<Mapping>, KernelError> {
    steady(kernel, || {
        let task = Snapshot::take(kernel, "task_struct", address)?;
        let mm = task.number("mm")?;
        if !kernel_pointer(mm) {
            return Ok(Vec::new());
        }
        let fs = task.number("fs")?;
        let root = kernel_pointer(fs)
            .then(|| path::read_path(kernel, fs + offset(kernel, "fs_struct", "root").ok()?).ok())
            .flatten();
        let space = Space {
            kernel,
            mm: Snapshot::take(kernel, "mm_struct", mm)?,
            pages: UserSpace::of(kernel, mm)?,
            root,
        };
        let mut found = Vec::new();
        for area in areas(kernel, space.mm.at("mm_mt")?)? {
            found.extend(space.mapping(area)?);
        }
        found.sort_by_key(|m| m.start);
        found.dedup_by_key(|m| m.start);
        Ok(found)
    })
}
