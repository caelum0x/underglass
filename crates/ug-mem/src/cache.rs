//! A page cache with second-chance eviction: a walk touches the same page
//! tables and structures again and again, and each miss is a system call.

use std::collections::HashMap;

use crate::PAGE;

const BYTES: usize = PAGE as usize;

struct Slot {
    page: u64,
    used: bool,
    bytes: Box<[u8; BYTES]>,
}

pub(crate) struct PageCache {
    index: HashMap<u64, usize>,
    slots: Vec<Slot>,
    capacity: usize,
    hand: usize,
}

impl PageCache {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            index: HashMap::new(),
            slots: Vec::new(),
            capacity: capacity.max(1),
            hand: 0,
        }
    }

    pub(crate) fn get(&mut self, page: u64) -> Option<&[u8; BYTES]> {
        let at = *self.index.get(&page)?;
        let slot = &mut self.slots[at];
        slot.used = true;
        Some(&slot.bytes)
    }

    pub(crate) fn put(&mut self, page: u64, bytes: &[u8]) {
        let at = match self.index.get(&page) {
            Some(at) => *at,
            None if self.slots.len() < self.capacity => {
                self.slots.push(Slot {
                    page,
                    used: false,
                    bytes: Box::new([0; BYTES]),
                });
                self.slots.len() - 1
            }
            None => self.evict(),
        };
        self.index.remove(&self.slots[at].page);
        self.index.insert(page, at);
        let slot = &mut self.slots[at];
        slot.page = page;
        slot.bytes.copy_from_slice(bytes);
    }

    fn evict(&mut self) -> usize {
        loop {
            let at = self.hand;
            self.hand = (self.hand + 1) % self.slots.len();
            if !std::mem::take(&mut self.slots[at].used) {
                return at;
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.index.clear();
        self.slots.clear();
        self.hand = 0;
    }
}
