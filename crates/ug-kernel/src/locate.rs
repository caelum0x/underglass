//! Finding a kernel that was loaded at a random place and runs at another.
//!
//! The physical base is aligned to 2 MiB, and the banner stands at a fixed
//! distance from it: a 2 GiB machine has 1024 places to look, a few pages in
//! all, not 2 GiB to search. The virtual slide is then what the kernel added
//! to the address of its own top page table, and the table must translate the
//! kernel back to where it was found.

use serde::Serialize;
use ug_mem::{GuestPhys, MemError};
use ug_profile::Profile;

use crate::error::KernelError;
use crate::paging::translate;

const ALIGN: u64 = 2 << 20;
/// The window a kernel is slid in (`KERNEL_IMAGE_SIZE` with KASLR).
const WINDOW: u64 = 1 << 30;
/// More kernels than this in one memory are not looked at.
const MOST_FOUND: usize = 8;

/// Where a kernel stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Bases {
    /// Guest physical address of `_text`.
    pub text_physical: u64,
    /// What is added to a link-time address to get the running one.
    pub slide: u64,
    /// Guest physical address of the kernel's top page table.
    pub page_table: u64,
    pub levels: u8,
    /// Where the direct map of all memory, `vmalloc` and the page array begin;
    /// zero where the kernel has no such variable.
    pub page_offset: u64,
    pub vmalloc: u64,
    pub vmemmap: u64,
}

struct Seeker<'a> {
    memory: &'a dyn GuestPhys,
    profile: &'a Profile,
    text: u64,
}

impl Seeker<'_> {
    fn linked(&self, name: &str) -> Result<u64, KernelError> {
        self.profile
            .symbols
            .address(name)
            .ok_or_else(|| KernelError::NoSymbol(name.to_owned()))
    }

    fn offset(&self, structure: &str, field: &str) -> Result<u64, KernelError> {
        self.profile
            .types
            .field(structure, field)
            .map(|f| u64::from(f.offset))
            .ok_or_else(|| KernelError::NoField(format!("{structure}.{field}")))
    }

    fn mismatch(&self, why: impl Into<String>) -> KernelError {
        KernelError::Mismatch {
            profile: self.profile.id(),
            why: why.into(),
        }
    }

    /// The word of the kernel image that stands `name - _text` past `base`.
    fn image_word(&self, base: u64, name: &str, offset: u64) -> Result<u64, KernelError> {
        let at = base + (self.linked(name)? - self.text) + offset;
        let mut word = [0; 8];
        self.memory.read(at, &mut word)?;
        Ok(u64::from_le_bytes(word))
    }

    /// Everything else, checked against itself, for a base where the banner stands.
    fn verify(&self, base: u64) -> Result<Bases, KernelError> {
        let table_linked = self.linked("init_top_pgt")?;
        let page_table = base + (table_linked - self.text);
        let pgd = self.offset("mm_struct", "pgd")?;
        let slide = self
            .image_word(base, "init_mm", pgd)?
            .wrapping_sub(table_linked);
        if !slide.is_multiple_of(ALIGN) || slide >= WINDOW {
            return Err(self.mismatch(format!("init_mm.pgd gives a slide of {slide:#x}")));
        }
        let five = match self.profile.symbols.address("__pgtable_l5_enabled") {
            Some(_) => self.image_word(base, "__pgtable_l5_enabled", 0)? as u32 != 0,
            None => false,
        };
        let levels = if five { 5 } else { 4 };

        // The table must lead back to where the kernel was found, at its start,
        // at its banner and at its first task.
        for name in ["_text", "linux_banner", "init_task"] {
            let linked = self.linked(name)?;
            let physical = translate(self.memory, page_table, levels, linked + slide)?;
            if physical != base + (linked - self.text) {
                return Err(self.mismatch(format!("{name} translates to {physical:#x}")));
            }
        }
        let comm = self.linked("init_task")? - self.text + self.offset("task_struct", "comm")?;
        let mut name = [0; 8];
        self.memory.read(base + comm, &mut name)?;
        if !name.starts_with(b"swapper") {
            return Err(self.mismatch("init_task.comm is not \"swapper\""));
        }

        let variable = |name: &str| match self.profile.symbols.address(name) {
            Some(_) => self.image_word(base, name, 0),
            None => Ok(0),
        };
        Ok(Bases {
            text_physical: base,
            slide,
            page_table,
            levels,
            page_offset: variable("page_offset_base")?,
            vmalloc: variable("vmalloc_base")?,
            vmemmap: variable("vmemmap_base")?,
        })
    }

    /// Every place a whole kernel stands: a machine that restarted still holds
    /// the one before for a while, beside the one that runs.
    fn seek(&self) -> Result<Vec<Bases>, KernelError> {
        let distance = self.linked("linux_banner")?.wrapping_sub(self.text);
        let mut expected = self.profile.banner.clone().into_bytes();
        expected.push(0);
        let length = expected.len() as u64;
        let mut found = vec![0; expected.len()];
        let mut refused = None;
        let mut probes = 0;
        let mut base = 0;
        let mut whole = Vec::new();
        while base + distance + length <= self.memory.size() && whole.len() < MOST_FOUND {
            match self.memory.read(base + distance, &mut found) {
                Ok(()) if found == expected => match self.verify(base) {
                    Ok(bases) => whole.push(bases),
                    // A copy of the banner at a lucky place: look further.
                    Err(why) => refused = Some(why),
                },
                Ok(()) | Err(MemError::OutOfRange { .. }) => {}
                Err(other) => return Err(other.into()),
            }
            probes += 1;
            base += ALIGN;
        }
        if !whole.is_empty() {
            return Ok(whole);
        }
        Err(refused.unwrap_or_else(|| KernelError::NotFound {
            profile: self.profile.id(),
            probes,
        }))
    }
}

/// Never empty.
pub(crate) fn locate(memory: &dyn GuestPhys, profile: &Profile) -> Result<Vec<Bases>, KernelError> {
    let text = profile
        .symbols
        .address("_text")
        .ok_or_else(|| KernelError::NoSymbol("_text".into()))?;
    Seeker {
        memory,
        profile,
        text,
    }
    .seek()
}
