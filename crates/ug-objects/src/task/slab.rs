//! Every `task_struct` the allocator has given out, found through the array
//! that describes each page of memory: no list of the kernel is trusted.

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

use crate::snapshot::{field, little, size, variant};

/// 256 GiB of pages: a larger `max_pfn` is not one.
const MOST_PAGES: u64 = 1 << 26;
const LARGEST_OBJECT: u64 = 64 << 10;

/// What the slab of a cache looks like.
struct Cache {
    address: u64,
    /// Bytes from one object to the next, and before the first.
    size: u64,
    pad: u64,
}

fn cache(kernel: &Kernel, pointer: &str, object: &str) -> Result<Cache, KernelError> {
    let address = kernel.u64(kernel.symbol(pointer)?)?;
    let cache = kernel.object("kmem_cache", address)?;
    let found = Cache {
        address,
        size: cache.number("size")?,
        pad: cache.number("red_left_pad")?,
    };
    if found.size < size(kernel, object)?.min(PAGE) || found.size > LARGEST_OBJECT {
        return Err(KernelError::Corrupt {
            what: "a slab cache",
            address,
            why: format!("objects of {} bytes", found.size),
        });
    }
    Ok(found)
}

/// The address of every object of every slab of the cache, free ones included.
fn objects(kernel: &Kernel, cache: &Cache) -> Result<Vec<u64>, KernelError> {
    let entry = size(kernel, "page")?;
    let (type_at, _) = field(kernel, "slab", "__page_type")?;
    let (cache_at, _) = field(kernel, "slab", "slab_cache")?;
    let (count_at, count) = field(kernel, "slab", "objects")?;
    let (first, width) = count.bits.unwrap_or((0, 16));
    let slab = variant(kernel, "pagetype", "PGTY_slab")?;
    let pages = kernel.u64(kernel.symbol("max_pfn")?)?;
    let bases = kernel.bases();
    if pages > MOST_PAGES || entry == 0 || !PAGE.is_multiple_of(entry) {
        return Err(KernelError::Corrupt {
            what: "the page array",
            address: bases.vmemmap,
            why: format!("{pages} pages of {entry} bytes each"),
        });
    }
    let mut found = Vec::new();
    let mut chunk = vec![0; PAGE as usize];
    let per_chunk = PAGE / entry;
    for start in (0..pages).step_by(per_chunk as usize) {
        match kernel.read(bases.vmemmap + start * entry, &mut chunk) {
            Ok(()) => {}
            // A hole in memory has no entries.
            Err(KernelError::NotMapped { .. }) => continue,
            Err(other) => return Err(other),
        }
        for (index, page) in chunk.chunks_exact(entry as usize).enumerate() {
            let word = |at: u32, length: usize| little(&page[at as usize..at as usize + length]);
            // A tail page holds its head's address where a slab names its cache.
            if word(type_at, 4) >> 24 != slab || word(cache_at, 8) != cache.address {
                continue;
            }
            let objects = (word(count_at, 4) >> first) & ((1 << width) - 1);
            let frame = start + index as u64;
            let base = bases.page_offset + frame * PAGE + cache.pad;
            // An order-3 slab is the largest the allocator makes by default.
            found.extend((0..objects.min(8 * PAGE / cache.size)).map(|i| base + i * cache.size));
        }
    }
    Ok(found)
}

/// Every task structure the allocator holds, in use or not.
pub fn tasks(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    let cache = cache(kernel, "task_struct_cachep", "task_struct")?;
    objects(kernel, &cache)
}
