//! The names of the allocator's caches.

use std::collections::HashMap;

use ug_kernel::{Kernel, KernelError};
use ug_objects::snapshot::offset;

pub struct Caches {
    names: HashMap<u64, String>,
    cache_at: u64,
}

impl Caches {
    pub fn read(kernel: &Kernel) -> Result<Self, KernelError> {
        let head = kernel.symbol("slab_caches")?;
        let mut names = HashMap::new();
        for cache in kernel.list(head, "kmem_cache", "list")? {
            let name = cache
                .number("name")
                .and_then(|at| kernel.text(at, 64))
                .unwrap_or_else(|_| "unnamed".into());
            names.insert(cache.address(), name);
        }
        Ok(Self {
            names,
            cache_at: offset(kernel, "slab", "slab_cache")?,
        })
    }

    pub fn name(&self, cache: u64) -> Option<&str> {
        self.names.get(&cache).map(String::as_str)
    }

    /// The cache of the slab whose descriptor is at `slab`.
    pub fn cache_of(&self, kernel: &Kernel, slab: u64) -> Option<u64> {
        let cache = kernel.u64(slab + self.cache_at).ok()?;
        self.names.contains_key(&cache).then_some(cache)
    }

    pub fn of_slab(&self, kernel: &Kernel, slab: u64) -> String {
        self.cache_of(kernel, slab)
            .and_then(|cache| self.name(cache))
            .unwrap_or("a cache that is not listed")
            .to_owned()
    }
}
