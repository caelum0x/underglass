//! One owner for every frame of memory.

use std::collections::HashMap;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::{PAGE, Run};
use ug_objects::steady::{kernel_pointer, steady};

use crate::files::Files;
use crate::frames::{Frames, Page};
use crate::kernel_map::{Area, KernelMap};
use crate::slabs::Caches;
use crate::users::{Process, Users};

/// What kind of thing holds a frame, in the order reports list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Process,
    FileCache,
    Slab,
    KernelStack,
    PageTables,
    Module,
    Bpf,
    Vmalloc,
    Kernel,
    KernelImage,
    PageArray,
    Reserved,
    Free,
    NoMemory,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::Process => "memory of processes",
            Category::FileCache => "cached files",
            Category::Slab => "kernel objects (slab)",
            Category::KernelStack => "kernel stacks",
            Category::PageTables => "page tables",
            Category::Module => "kernel modules",
            Category::Bpf => "BPF programs",
            Category::Vmalloc => "vmalloc",
            Category::Kernel => "kernel, page by page",
            Category::KernelImage => "kernel image",
            Category::PageArray => "the page array",
            Category::Reserved => "reserved at boot",
            Category::Free => "free",
            Category::NoMemory => "no memory there",
        }
    }
}

/// One thing that holds frames: a process's heap, one file, one slab cache.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Owner {
    pub category: Category,
    pub name: String,
    /// The part of it: `heap`, `text`, a section of the image.
    pub part: Option<String>,
    pub pid: Option<u32>,
}

impl Owner {
    pub fn shown(&self) -> String {
        match (&self.part, self.pid) {
            (Some(part), Some(pid)) => format!("{} ({pid}) {part}", self.name),
            (None, Some(pid)) => format!("{} ({pid})", self.name),
            (Some(part), None) => format!("{} {part}", self.name),
            (None, None) => self.name.clone(),
        }
    }
}

/// Every frame of one memory with its owner.
pub struct Census {
    owners: Vec<Owner>,
    ids: HashMap<Owner, u32>,
    of: Vec<u32>,
    pub(crate) frames: Frames,
    pub(crate) users: Users,
}

impl Census {
    pub fn frames_total(&self) -> usize {
        self.of.len()
    }

    pub fn owner(&self, frame: usize) -> Option<&Owner> {
        self.owners.get(*self.of.get(frame)? as usize)
    }

    pub fn owners(&self) -> &[Owner] {
        &self.owners
    }

    pub fn owner_id(&self, frame: usize) -> Option<u32> {
        self.of.get(frame).copied()
    }

    /// The processes that have this frame in their address space.
    pub fn mapped_by(&self, frame: usize) -> &[Process] {
        self.users.of(frame)
    }

    fn intern(&mut self, owner: Owner) -> u32 {
        if let Some(id) = self.ids.get(&owner) {
            return *id;
        }
        let id = self.owners.len() as u32;
        self.owners.push(owner.clone());
        self.ids.insert(owner, id);
        id
    }

    /// Frames of the runs of guest physical memory, each counted once.
    pub fn frames_of(&self, runs: &[Run]) -> Vec<usize> {
        let mut found = Vec::new();
        for run in runs {
            let first = (run.start / PAGE) as usize;
            let after = (run.end().div_ceil(PAGE) as usize).min(self.of.len());
            found.extend(first.min(after)..after);
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The census of a memory, taken again where a running machine changed
    /// something under a walk.
    pub fn take(kernel: &Kernel) -> Result<Self, KernelError> {
        steady(kernel, || Self::look(kernel))
    }

    fn look(kernel: &Kernel) -> Result<Self, KernelError> {
        let frames = Frames::read(kernel)?;
        let users = Users::walk(kernel, &frames)?;
        let map = KernelMap::walk(kernel)?;
        let mut census = Census {
            owners: Vec::new(),
            ids: HashMap::new(),
            of: Vec::new(),
            users,
            frames,
        };
        let mut naming = Naming {
            kernel,
            caches: Caches::read(kernel)?,
            files: Files::new(kernel),
            image: Image::of(kernel)?,
            map,
        };
        let count = census.frames.pages.len();
        let mut of = vec![u32::MAX; count];

        // Free blocks first: only their first descriptor says what they are.
        let free = census.intern(plain(Category::Free, "free"));
        for frame in 0..count {
            let page = census.frames.pages[frame];
            if page.described && page.kind() == census.frames.meaning.buddy && page.private <= 12 {
                let after = (frame + (1 << page.private)).min(count);
                of[frame..after].fill(free);
            }
        }
        // A whole compound page has one owner: named once, at its head.
        let mut heads: HashMap<usize, u32> = HashMap::new();
        for (frame, slot) in of.iter_mut().enumerate() {
            if *slot != u32::MAX {
                continue;
            }
            let head = census.frames.head(frame);
            if head != frame
                && let Some(id) = heads.get(&head)
                && census.users.of(frame).is_empty()
            {
                *slot = *id;
                continue;
            }
            let owner = naming.name(&census.frames, &census.users, head, frame)?;
            let id = census.intern(owner);
            if census.frames.head(frame) == frame {
                heads.insert(frame, id);
            }
            *slot = id;
        }
        census.of = of;
        Ok(census)
    }
}

pub(crate) fn plain(category: Category, name: impl Into<String>) -> Owner {
    Owner {
        category,
        name: name.into(),
        part: None,
        pid: None,
    }
}

/// Where the parts of the kernel image lie in physical memory.
struct Image {
    parts: Vec<(&'static str, u64, u64)>,
    descriptors: std::ops::Range<u64>,
}

impl Image {
    fn of(kernel: &Kernel) -> Result<Self, KernelError> {
        let bases = kernel.bases();
        let text = kernel.symbol("_text")?;
        let physical = |address: u64| bases.text_physical + address.wrapping_sub(text);
        let parts = [
            ("code", "_text", "_etext"),
            ("constants", "__start_rodata", "__end_rodata"),
            ("data", "_sdata", "_edata"),
            ("zeroed data", "__bss_start", "__bss_stop"),
        ]
        .into_iter()
        .filter_map(|(name, start, end)| {
            let (start, end) = (kernel.symbol(start).ok()?, kernel.symbol(end).ok()?);
            (start < end).then(|| (name, physical(start), physical(end)))
        })
        .collect();
        // The array of descriptors is itself in memory: where its first and
        // last pages lie.
        let pages = kernel.u64(kernel.symbol("max_pfn")?)?;
        let entry = ug_objects::snapshot::size(kernel, "page")?;
        let first = kernel.translate(bases.vmemmap).unwrap_or(0);
        let last = kernel
            .translate(bases.vmemmap + pages.saturating_sub(1) * entry)
            .unwrap_or(0);
        Ok(Self {
            parts,
            descriptors: first.min(last)..first.max(last) + 1,
        })
    }
}

struct Naming<'k> {
    kernel: &'k Kernel,
    caches: Caches,
    files: Files<'k>,
    image: Image,
    map: KernelMap,
}

impl Naming<'_> {
    fn reserved(&self, physical: u64) -> Owner {
        let part = self
            .image
            .parts
            .iter()
            .find(|(_, start, end)| (*start..*end).contains(&physical))
            .map(|(name, ..)| *name);
        match part {
            Some(part) => Owner {
                part: Some(part.into()),
                ..plain(Category::KernelImage, "kernel")
            },
            None if self.image.descriptors.contains(&physical) => {
                plain(Category::PageArray, "page descriptors")
            }
            None => plain(
                Category::Reserved,
                "taken before the page allocator ran (early tables, per-processor data)",
            ),
        }
    }

    /// The owner of `frame`, whose compound page begins at `head`.
    fn name(
        &mut self,
        frames: &Frames,
        users: &Users,
        head: usize,
        frame: usize,
    ) -> Result<Owner, KernelError> {
        let meaning = frames.meaning;
        let page: Page = frames.pages[frame];
        if !page.described {
            return Ok(plain(Category::NoMemory, "no memory there"));
        }
        let physical = frame as u64 * PAGE;
        if page.reserved(&meaning) {
            return Ok(self.reserved(physical));
        }
        let first = frames.pages[head];
        let kind = first.kind();
        if kind == meaning.slab {
            let name = self.caches.of_slab(self.kernel, frames.descriptor_of(head));
            return Ok(plain(Category::Slab, name));
        }
        if kind == meaning.table {
            return Ok(plain(Category::PageTables, "page tables"));
        }
        if kind == meaning.offline {
            return Ok(plain(Category::Free, "given back to the host"));
        }
        if kind == meaning.large_kmalloc {
            return Ok(plain(Category::Slab, "kmalloc, large"));
        }
        if kind == meaning.hugetlb {
            return Ok(plain(Category::Kernel, "huge pages set aside"));
        }
        if kind == meaning.zsmalloc {
            return Ok(plain(Category::Kernel, "compressed swap"));
        }
        if first.references == 0 && kind != meaning.guard {
            return Ok(plain(Category::Free, "free"));
        }
        let anonymous = first.mapping & 1 == 1;
        if let Some(user) = users.of(frame).first()
            && anonymous
        {
            return Ok(Owner {
                category: Category::Process,
                name: user.command.clone(),
                part: Some(users.part(frame).to_owned()),
                pid: Some(user.pid),
            });
        }
        // An anonymous page's mapping is not a file's: its low bits say so.
        if first.mapping != 0
            && first.mapping & 3 == 0
            && kernel_pointer(first.mapping)
            && let Some(path) = self.files.of_mapping(first.mapping)
        {
            return Ok(plain(Category::FileCache, path));
        }
        if let Some(area) = self.map.of(frame) {
            return Ok(match area {
                Area::Stack { pid, command } => Owner {
                    pid: Some(*pid),
                    ..plain(Category::KernelStack, command.clone())
                },
                Area::Module(name) => plain(Category::Module, name.clone()),
                Area::Bpf => plain(Category::Bpf, "compiled BPF"),
                Area::Vmalloc => plain(Category::Vmalloc, "vmalloc"),
            });
        }
        if anonymous {
            return Ok(plain(Category::Process, "anonymous, mapped by nobody now"));
        }
        // Pages a process maps that are neither anonymous nor a file's: the
        // kernel's own pages shown to it, such as the vDSO.
        if !users.of(frame).is_empty() {
            return Ok(plain(Category::Kernel, "shared with programs"));
        }
        Ok(plain(
            Category::Kernel,
            "allocated by drivers and the kernel",
        ))
    }
}
