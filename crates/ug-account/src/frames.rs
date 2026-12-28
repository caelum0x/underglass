//! The page array: one `struct page` for every frame of memory, read whole.

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;
use ug_objects::snapshot::{little, offset, size, variant};

/// 256 GiB of frames: a larger `max_pfn` is not one.
const MOST_FRAMES: u64 = 1 << 26;

/// The words of one `struct page` the census asks about.
#[derive(Debug, Clone, Copy, Default)]
pub struct Page {
    pub described: bool,
    pub flags: u64,
    /// Of a tail page: its head's descriptor, with bit 0 set.
    pub head: u64,
    pub mapping: u64,
    pub index: u64,
    pub private: u64,
    pub page_type: u32,
    pub references: u32,
}

/// The numbers of the profile's kernel that give a page's words their meaning.
#[derive(Debug, Clone, Copy)]
pub struct Meaning {
    reserved: u64,
    head: u64,
    pub buddy: u32,
    pub slab: u32,
    pub table: u32,
    pub offline: u32,
    pub large_kmalloc: u32,
    pub hugetlb: u32,
    pub zsmalloc: u32,
    pub guard: u32,
}

impl Meaning {
    pub fn of(kernel: &Kernel) -> Result<Self, KernelError> {
        let flag = |name| variant(kernel, "pageflags", name).map(|bit| 1u64 << (bit & 63));
        let kind = |name| variant(kernel, "pagetype", name).map(|value| value as u32);
        Ok(Self {
            reserved: flag("PG_reserved")?,
            head: flag("PG_head")?,
            buddy: kind("PGTY_buddy")?,
            slab: kind("PGTY_slab")?,
            table: kind("PGTY_table")?,
            offline: kind("PGTY_offline")?,
            large_kmalloc: kind("PGTY_large_kmalloc")?,
            hugetlb: kind("PGTY_hugetlb")?,
            zsmalloc: kind("PGTY_zsmalloc")?,
            guard: kind("PGTY_guard")?,
        })
    }
}

impl Page {
    pub fn reserved(&self, meaning: &Meaning) -> bool {
        self.flags & meaning.reserved != 0
    }

    /// The high byte of `page_type`, which names what the page is used as.
    pub fn kind(&self) -> u32 {
        self.page_type >> 24
    }
}

pub struct Frames {
    pub pages: Vec<Page>,
    pub meaning: Meaning,
    descriptor: u64,
    array: u64,
}

impl Frames {
    pub fn read(kernel: &Kernel) -> Result<Self, KernelError> {
        let entry = size(kernel, "page")?;
        let array = kernel.bases().vmemmap;
        let count = kernel.u64(kernel.symbol("max_pfn")?)?;
        if count > MOST_FRAMES || entry == 0 || !PAGE.is_multiple_of(entry) {
            return Err(KernelError::Corrupt {
                what: "the page array",
                address: array,
                why: format!("{count} frames of {entry} bytes each"),
            });
        }
        let at = |name| offset(kernel, "page", name).map(|at| at as usize);
        let (flags, head, mapping) = (at("flags")?, at("compound_head")?, at("mapping")?);
        let (index, private) = (at("__folio_index")?, at("private")?);
        let (page_type, references) = (at("page_type")?, at("_refcount")?);
        let last = [flags, head, mapping, index, private].into_iter().max();
        if last.is_none_or(|last| last + 8 > entry as usize)
            || page_type.max(references) + 4 > entry as usize
        {
            return Err(KernelError::NoField("page fields past its end".into()));
        }

        let mut pages = vec![Page::default(); count as usize];
        let per_chunk = (PAGE / entry) as usize;
        let mut chunk = vec![0; PAGE as usize];
        for (number, slot) in pages.chunks_mut(per_chunk).enumerate() {
            let start = array + (number * per_chunk) as u64 * entry;
            match kernel.read(start, &mut chunk) {
                Ok(()) => {}
                // A stretch of addresses with no memory has no descriptors.
                Err(KernelError::NotMapped { .. }) => continue,
                Err(other) => return Err(other),
            }
            for (page, bytes) in slot.iter_mut().zip(chunk.chunks_exact(entry as usize)) {
                let word = |at: usize| little(&bytes[at..at + 8]);
                let half = |at: usize| little(&bytes[at..at + 4]) as u32;
                *page = Page {
                    described: true,
                    flags: word(flags),
                    head: word(head),
                    mapping: word(mapping),
                    index: word(index),
                    private: word(private),
                    page_type: half(page_type),
                    references: half(references),
                };
            }
        }
        Ok(Self {
            pages,
            meaning: Meaning::of(kernel)?,
            descriptor: entry,
            array,
        })
    }

    /// The frame whose descriptor stands at `address`.
    pub fn frame_of(&self, address: u64) -> Option<usize> {
        let from = address.checked_sub(self.array)?;
        let frame = (from / self.descriptor) as usize;
        (from % self.descriptor == 0 && frame < self.pages.len()).then_some(frame)
    }

    pub fn descriptor_of(&self, frame: usize) -> u64 {
        self.array + frame as u64 * self.descriptor
    }

    /// The first frame of the compound page `frame` is part of, itself for a
    /// page that stands alone.
    pub fn head(&self, frame: usize) -> usize {
        let word = self.pages[frame].head;
        if word & 1 == 0 {
            return frame;
        }
        match self.frame_of(word - 1) {
            Some(head) if head <= frame && self.pages[head].flags & self.meaning.head != 0 => head,
            _ => frame,
        }
    }
}
