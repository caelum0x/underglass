//! The three places the kernel itself keeps its modules in.

use ug_kernel::{Kernel, KernelError, Module};

use crate::snapshot::{Snapshot, offset, size, variant};
use crate::steady::kernel_pointer;

/// Larger than any module's code.
const LARGEST: u64 = 1 << 30;
/// Modules in the tree; a tree with more nodes goes in circles.
const MOST: usize = 1 << 14;

pub struct Loaded {
    pub module: Module,
    /// Fully loaded and not on its way out.
    pub live: bool,
}

/// The `struct module` at `address`, refused unless it reads like one.
pub fn read(kernel: &Kernel, address: u64) -> Result<Loaded, KernelError> {
    let module = Snapshot::take(kernel, "module", address)?;
    let state = module.number("state")?;
    let name = module.text("name")?;
    let text = module_memory(kernel, address, "MOD_TEXT")?;
    let printable = !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic());
    let last = variant(kernel, "module_state", "MODULE_STATE_UNFORMED")?;
    if state > last || !printable || !kernel_pointer(text.0) || text.1 > LARGEST {
        return Err(KernelError::Corrupt {
            what: "a module",
            address,
            why: format!("state {state}, name {name:?}"),
        });
    }
    Ok(Loaded {
        live: state == variant(kernel, "module_state", "MODULE_STATE_LIVE")?,
        module: Module {
            name,
            address,
            text: text.0,
            text_size: text.1,
        },
    })
}

/// Base and size of one kind of a module's memory.
pub fn module_memory(kernel: &Kernel, module: u64, kind: &str) -> Result<(u64, u64), KernelError> {
    let index = variant(kernel, "mod_mem_type", kind)?;
    let entry = module + offset(kernel, "module", "mem")? + index * size(kernel, "module_memory")?;
    let memory = Snapshot::take(kernel, "module_memory", entry)?;
    Ok((memory.number("base")?, memory.number("size")?))
}

/// Every base and size of a module's memory, the empty ones left out.
pub fn all_memory(kernel: &Kernel, module: u64) -> Result<Vec<(u64, u64)>, KernelError> {
    let kinds = variant(kernel, "mod_mem_type", "MOD_MEM_NUM_TYPES")?.min(16);
    let start = module + offset(kernel, "module", "mem")?;
    let step = size(kernel, "module_memory")?;
    let mut found = Vec::new();
    for index in 0..kinds {
        let memory = Snapshot::take(kernel, "module_memory", start + index * step)?;
        let (base, length) = (memory.number("base")?, memory.number("size")?);
        if kernel_pointer(base) && length > 0 && length <= LARGEST {
            found.push((base, length));
        }
    }
    Ok(found)
}

pub fn list(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let found = kernel.list(kernel.symbol("modules")?, "module", "list")?;
    Ok(found.iter().map(|m| m.address()).collect())
}

/// The modules behind the objects of `/sys/module`; built-in code has an
/// object there and no module.
pub fn kset(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let set = kernel.u64(kernel.symbol("module_kset")?)?;
    let head = kernel.object("kset", set)?.at("list")?;
    let inside = offset(kernel, "module_kobject", "kobj")?;
    let mut found = Vec::new();
    for object in kernel.list(head, "kobject", "entry")? {
        let holder = object.address().wrapping_sub(inside);
        let module = kernel.object("module_kobject", holder)?.number("mod")?;
        if kernel_pointer(module) {
            found.push(module);
        }
    }
    Ok(found)
}

/// The modules of `mod_tree`, by which the kernel finds whose code an address is.
pub fn tree(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let root = kernel.symbol("mod_tree")? + offset(kernel, "mod_tree_root", "root.tree")?;
    // A latch tree keeps two copies; the first is complete between changes.
    let node = offset(kernel, "mod_tree_node", "node.node")?;
    let mut waiting = vec![kernel.u64(root)?];
    let mut found = Vec::new();
    let mut seen = 0;
    while let Some(at) = waiting.pop() {
        if !kernel_pointer(at) {
            continue;
        }
        seen += 1;
        if seen > MOST {
            return Err(KernelError::Corrupt {
                what: "the module tree",
                address: at,
                why: "more nodes than modules".into(),
            });
        }
        let links = kernel.object("rb_node", at)?;
        waiting.push(links.number("rb_left")?);
        waiting.push(links.number("rb_right")?);
        let holder = at.wrapping_sub(node);
        let module = kernel.object("mod_tree_node", holder)?.number("mod")?;
        if kernel_pointer(module) && !found.contains(&module) {
            found.push(module);
        }
    }
    Ok(found)
}
