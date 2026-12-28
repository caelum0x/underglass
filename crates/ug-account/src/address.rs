//! What stands at an address. A number out of a register, a stack or a crash
//! report is turned into the thing it is: a function and how far into it, a
//! field of one process's structure, a byte of a file, a place on a stack.

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;
use ug_objects::detail::path;
use ug_objects::steady::kernel_pointer;
use ug_objects::wait::Unwinder;
use ug_profile::TypeTable;

use crate::census::{Category, Census};
use crate::kernel_map::Regions;
use crate::slabs::Caches;

/// Structures inside structures followed to name one byte.
const DEEPEST: u32 = 8;

/// The caches whose objects are one known structure.
const HELD: &[(&str, &str)] = &[
    ("task_struct", "task_struct"),
    ("mm_struct", "mm_struct"),
    ("vm_area_struct", "vm_area_struct"),
    ("files_cache", "files_struct"),
    ("fs_cache", "fs_struct"),
    ("signal_cache", "signal_struct"),
    ("sighand_cache", "sighand_struct"),
    ("cred", "cred"),
    ("pid", "pid"),
    ("dentry", "dentry"),
    ("filp", "file"),
    ("inode_cache", "inode"),
    ("ext4_inode_cache", "ext4_inode_info"),
    ("shmem_inode_cache", "shmem_inode_info"),
    ("proc_inode_cache", "proc_inode"),
    ("sock_inode_cache", "socket_alloc"),
    ("kernfs_node_cache", "kernfs_node"),
    ("mnt_cache", "mount"),
    ("maple_node", "maple_node"),
    ("anon_vma", "anon_vma"),
    ("TCP", "tcp_sock"),
    ("UDP", "udp_sock"),
    ("UNIX", "unix_sock"),
    ("UNIX-STREAM", "unix_sock"),
    ("skbuff_head_cache", "sk_buff"),
];

/// Variables of the image that are one structure.
const VARIABLES: &[(&str, &str)] = &[
    ("init_task", "task_struct"),
    ("init_mm", "mm_struct"),
    ("init_uts_ns", "uts_namespace"),
    ("init_pid_ns", "pid_namespace"),
    ("init_net", "net"),
    ("init_cred", "cred"),
    ("init_nsproxy", "nsproxy"),
    ("serial8250_reg", "uart_driver"),
];

#[derive(Debug, Clone, Serialize)]
pub struct At {
    pub address: u64,
    pub physical: Option<u64>,
    /// The shortest answer: `field comm of the task_struct of sleep (63)`.
    pub what: String,
    /// What else is true of it.
    pub more: Vec<String>,
}

/// The fields that lead to byte `at` of a structure: `se.vruntime`,
/// `comm[3]`. Of the arms of a union the first named one is taken.
pub fn field_path(types: &TypeTable, structure: &str, at: u64) -> Option<String> {
    fn walk(types: &TypeTable, structure: &str, at: u64, depth: u32) -> Option<String> {
        let layout = types.layout(structure)?;
        let (name, field) = layout
            .fields
            .iter()
            .filter(|(_, f)| {
                let start = u64::from(f.offset);
                start <= at && at < start + u64::from(f.size.max(1))
            })
            .min_by_key(|(name, f)| (name.starts_with('_'), at - u64::from(f.offset), f.size))?;
        let inside = at - u64::from(field.offset);
        if let Some((element, _)) = field.array() {
            let step = u64::from(types.size_of(element)?.max(1));
            let index = inside / step;
            let rest = inside % step;
            return Some(match walk(types, element, rest, depth + 1) {
                Some(deeper) if depth < DEEPEST => format!("{name}[{index}].{deeper}"),
                _ => format!("{name}[{index}]"),
            });
        }
        if depth < DEEPEST
            && types.layout(&field.ty).is_some()
            && let Some(deeper) = walk(types, &field.ty, inside, depth + 1)
        {
            return Some(format!("{name}.{deeper}"));
        }
        Some(match inside {
            0 => name.clone(),
            n => format!("{name}+{n}"),
        })
    }
    walk(types, structure, at, 0)
}

/// Everything needed to answer for many addresses of one memory.
pub struct Reader<'k> {
    kernel: &'k Kernel,
    census: Census,
    caches: Caches,
    regions: Regions,
    unwinder: Unwinder<'k>,
}

impl<'k> Reader<'k> {
    pub fn new(kernel: &'k Kernel) -> Result<Self, KernelError> {
        Ok(Self {
            census: Census::take(kernel)?,
            caches: Caches::read(kernel)?,
            regions: Regions::read(kernel)?,
            unwinder: Unwinder::new(kernel)?,
            kernel,
        })
    }

    pub fn census(&self) -> &Census {
        &self.census
    }

    pub fn kernel(&self) -> &'k Kernel {
        self.kernel
    }

    /// `symbol+0x1f`, for code and data of the image and of modules.
    pub fn symbol(&self, address: u64) -> Option<String> {
        if let Some((name, into)) = self.kernel.symbol_at(address) {
            return Some(format!("{name}+{into:#x}"));
        }
        let (module, _) = self.regions.module(address)?;
        let frame = self.unwinder.frame(address);
        (!frame.function.starts_with("0x"))
            .then(|| format!("{}+{:#x} [{module}]", frame.function, frame.offset))
    }

    /// `, field comm` for a variable of the image whose type is known.
    fn field_of_variable(&self, address: u64) -> String {
        let Some((name, into)) = self.kernel.symbol_at(address) else {
            return String::new();
        };
        VARIABLES
            .iter()
            .find(|(variable, _)| *variable == name)
            .and_then(|(_, s)| field_path(&self.kernel.profile().types, s, into))
            .map_or_else(String::new, |path| format!(", its field {path}"))
    }

    fn text_at(&self, address: u64, most: usize) -> Option<String> {
        self.kernel.text(address, most).ok()
    }

    /// Which object of which structure, by name where it has one.
    fn object_name(&self, structure: &str, object: u64) -> Option<String> {
        let kernel = self.kernel;
        let number = |field: &str| kernel.object(structure, object).ok()?.number(field).ok();
        match structure {
            "task_struct" => {
                let comm = kernel.object(structure, object).ok()?.text("comm").ok()?;
                Some(format!("{comm} ({})", number("pid")?))
            }
            "dentry" => path::name(kernel, object).ok(),
            "file" => path::of_file(kernel, object, None).ok(),
            "kmem_cache" => self.text_at(number("name")?, 64),
            "mm_struct" => {
                let owner = number("owner").filter(|a| kernel_pointer(*a))?;
                self.object_name("task_struct", owner)
            }
            _ => None,
        }
    }

    /// The task a kernel stack address belongs to, and what stands there.
    fn stack(&self, address: u64) -> Option<(String, Vec<String>)> {
        let (pid, command, into) = self.regions.stack(address)?;
        let what = format!("the kernel stack of {command} ({pid}), {into:#x} bytes above its end");
        let mut more = Vec::new();
        if let Ok(word) = self.kernel.u64(address)
            && let Some(symbol) = self.symbol(word)
        {
            more.push(format!(
                "the word there is a return address or pointer: {symbol}"
            ));
        }
        Some((what, more))
    }

    fn slab_object(&self, physical: u64, head: usize) -> Option<(String, Vec<String>)> {
        let kernel = self.kernel;
        let slab = self.census.frames.descriptor_of(head);
        let cache = self.caches.cache_of(kernel, slab)?;
        let name = self.caches.name(cache)?.to_owned();
        let cache = kernel.object("kmem_cache", cache).ok()?;
        let step = cache.number("size").ok()?.max(1);
        let pad = cache.number("red_left_pad").unwrap_or(0);
        let from = physical.checked_sub(head as u64 * PAGE + pad)?;
        let (index, into) = (from / step, from % step);
        let object = kernel.bases().page_offset + head as u64 * PAGE + pad + index * step;
        let structure = HELD
            .iter()
            .find(|(cache, _)| *cache == name)
            .map(|(_, s)| *s);
        let mut more = vec![format!(
            "object {index} of its slab, {step} bytes each, {into:#x} bytes into it, at {object:#x}"
        )];
        // A free object holds the allocator's chain, not the structure.
        let what = match structure {
            Some(structure) => {
                let field = field_path(&kernel.profile().types, structure, into)
                    .map_or_else(|| format!("byte {into:#x}"), |p| format!("field {p}"));
                match self.object_name(structure, object) {
                    Some(who) => format!("{field} of the {structure} of {who}"),
                    None => format!("{field} of a {structure}"),
                }
            }
            None => format!("byte {into:#x} of an object of the cache {name}"),
        };
        more.push(format!("cache {name}"));
        Some((what, more))
    }

    fn page(&self, address: u64, physical: u64) -> (String, Vec<String>) {
        let frame = (physical / PAGE) as usize;
        let head = self.census.frames.head(frame);
        let Some(owner) = self.census.owner(frame) else {
            return ("an address beyond the machine's memory".into(), Vec::new());
        };
        let within = physical % PAGE;
        match owner.category {
            Category::Slab => {
                if let Some(found) = self.slab_object(physical, head) {
                    return found;
                }
            }
            Category::FileCache => {
                let first = &self.census.frames.pages[head];
                let at = (first.index + (frame - head) as u64) * PAGE + within;
                let mut more = Vec::new();
                if let Some(user) = self.census.mapped_by(frame).first() {
                    more.push(format!("mapped by {} ({})", user.command, user.pid));
                }
                return (format!("byte {at:#x} of {}, cached", owner.name), more);
            }
            Category::Process => {
                let more = self
                    .census
                    .mapped_by(frame)
                    .iter()
                    .map(|p| format!("mapped by {} ({})", p.command, p.pid))
                    .collect();
                return (format!("memory of {}", owner.shown()), more);
            }
            Category::KernelStack => {
                if let Some(found) = self.stack(address) {
                    return found;
                }
            }
            _ => {}
        }
        (
            format!("{}: {}", owner.category.title(), owner.shown()),
            Vec::new(),
        )
    }

    /// The answer for a virtual address of the kernel.
    pub fn kernel_address(&self, address: u64) -> At {
        let answer = |physical, what: String, more: Vec<String>| At {
            address,
            physical,
            what,
            more,
        };
        if address < PAGE {
            return answer(
                None,
                "the null page: a pointer that was never set".into(),
                Vec::new(),
            );
        }
        if !kernel_pointer(address) {
            let what = "an address of a program's half: read it with the process it belongs to";
            return answer(None, what.into(), Vec::new());
        }
        let physical = self.kernel.translate(address).ok();
        if let Some(symbol) = self.symbol(address) {
            let kind = if self.kernel.is_text(address) {
                "code"
            } else if self.regions.module(address).is_some() {
                "a module"
            } else {
                "a variable of the kernel"
            };
            let field = self.field_of_variable(address);
            return answer(physical, format!("{symbol} ({kind}){field}"), Vec::new());
        }
        if let Some((what, more)) = self.stack(address) {
            return answer(physical, what, more);
        }
        match physical {
            Some(physical) => {
                let (what, more) = self.page(address, physical);
                answer(Some(physical), what, more)
            }
            None => answer(None, "nothing: no page is mapped there".into(), Vec::new()),
        }
    }

    /// The same for an address of physical memory.
    pub fn physical_address(&self, physical: u64) -> At {
        // Through the direct map, so that structures are read as usual.
        let address = self.kernel.bases().page_offset.wrapping_add(physical);
        let (what, mut more) = self.page(address, physical);
        more.push(format!("frame {}", physical / PAGE));
        At {
            address,
            physical: Some(physical),
            what,
            more,
        }
    }

    /// `0xffff…`, `phys:0x1000`, a symbol, or `symbol+0x10`.
    pub fn parse(&self, text: &str) -> Result<At, KernelError> {
        let number = |text: &str| {
            let digits = text.strip_prefix("0x").unwrap_or(text);
            u64::from_str_radix(digits, 16).ok()
        };
        if let Some(rest) = text.strip_prefix("phys:") {
            let physical = number(rest).ok_or_else(|| KernelError::NoSymbol(text.to_owned()))?;
            return Ok(self.physical_address(physical));
        }
        if let Some(address) = number(text) {
            return Ok(self.kernel_address(address));
        }
        let (name, into) = match text.split_once('+') {
            Some((name, into)) => (
                name,
                number(into).ok_or_else(|| KernelError::NoSymbol(text.to_owned()))?,
            ),
            None => (text, 0),
        };
        Ok(self.kernel_address(self.kernel.symbol(name)?.wrapping_add(into)))
    }

    /// The pointers held in the 8-byte words around an address, each named:
    /// what a person does by hand with a memory dump, done at once.
    pub fn words(&self, address: u64, count: u64) -> Vec<(u64, u64, Option<String>)> {
        (0..count)
            .filter_map(|index| {
                let at = address.wrapping_add(8 * index);
                let value = self.kernel.u64(at).ok()?;
                let named = (kernel_pointer(value) && value < u64::MAX - PAGE)
                    .then(|| self.kernel_address(value))
                    .filter(|at| at.physical.is_some())
                    .map(|at| at.what);
                Some((at, value, named))
            })
            .collect()
    }

    /// Whole lines of a structure with what each word is, for `--words`.
    pub fn text_of(&self, value: u64) -> String {
        let bytes = value.to_le_bytes();
        if bytes.iter().all(|b| *b == 0 || (0x20..0x7f).contains(b)) && value != 0 {
            let text = String::from_utf8_lossy(&bytes);
            return format!("\"{}\"", text.trim_end_matches('\0'));
        }
        String::new()
    }
}
