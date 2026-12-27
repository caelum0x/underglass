//! A located kernel: symbols at their running addresses, and virtual reads.

use std::sync::Arc;

use ug_mem::{GuestPhys, PAGE};
use ug_profile::Profile;

use crate::error::KernelError;
use crate::lives::{Life, running};
use crate::locate::{Bases, locate};
use crate::paging::translate;

/// The most one virtual read is asked for: more is a broken length.
const MOST: usize = 64 << 20;

#[derive(Clone)]
pub struct Kernel {
    memory: Arc<dyn GuestPhys>,
    profile: Arc<Profile>,
    bases: Bases,
    /// Why a kernel that died in this memory panicked, where this one is a later one.
    earlier_panic: Option<String>,
}

impl Kernel {
    /// Finds the profile's kernel in the memory, or says why it is not there.
    pub fn locate(memory: Arc<dyn GuestPhys>, profile: Arc<Profile>) -> Result<Self, KernelError> {
        let mut found: Vec<Self> = locate(memory.as_ref(), &profile)?
            .into_iter()
            .map(|bases| Self {
                memory: memory.clone(),
                profile: profile.clone(),
                bases,
                earlier_panic: None,
            })
            .collect();
        if found.len() == 1 {
            return Ok(found.remove(0));
        }
        let lives: Vec<Life> = found.iter().map(Life::of).collect();
        let chosen = running(&lives);
        let mut kernel = found.swap_remove(chosen);
        kernel.earlier_panic = lives
            .into_iter()
            .enumerate()
            .filter(|(at, _)| *at != chosen)
            .find_map(|(_, life)| life.panic);
        Ok(kernel)
    }

    /// Why an earlier kernel, still in this memory, panicked.
    pub fn earlier_panic(&self) -> Option<&str> {
        self.earlier_panic.as_deref()
    }

    pub fn bases(&self) -> Bases {
        self.bases
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn memory(&self) -> &Arc<dyn GuestPhys> {
        &self.memory
    }

    /// Reads from now on see the machine as it is now.
    pub fn refresh(&self) -> Result<(), KernelError> {
        Ok(self.memory.refresh()?)
    }

    /// The running address of a symbol of the image.
    pub fn symbol(&self, name: &str) -> Result<u64, KernelError> {
        self.profile
            .symbols
            .address(name)
            .map(|linked| linked.wrapping_add(self.bases.slide))
            .ok_or_else(|| KernelError::NoSymbol(name.to_owned()))
    }

    /// The symbol of the image a running address lies in, and how far into it.
    pub fn symbol_at(&self, address: u64) -> Option<(&str, u64)> {
        let linked = address.checked_sub(self.bases.slide)?;
        // Modules, heap and stacks are not part of the image.
        if linked < self.profile.symbols.address("_text")?
            || linked >= self.profile.symbols.address("_end").unwrap_or(u64::MAX)
        {
            return None;
        }
        let (symbol, into) = self.profile.symbols.at(linked)?;
        Some((&symbol.name, into))
    }

    /// Whether `address` is code of the kernel image.
    pub fn is_text(&self, address: u64) -> bool {
        match (self.symbol("_text"), self.symbol("_etext")) {
            (Ok(start), Ok(end)) => (start..end).contains(&address),
            _ => false,
        }
    }

    /// Guest physical address of a kernel virtual address.
    pub fn translate(&self, address: u64) -> Result<u64, KernelError> {
        self.translate_in(self.bases.page_table, address)
    }

    /// The same by another table: a process's, by the physical address of its top.
    pub fn translate_in(&self, table: u64, address: u64) -> Result<u64, KernelError> {
        translate(self.memory.as_ref(), table, self.bases.levels, address)
    }

    pub fn read(&self, address: u64, into: &mut [u8]) -> Result<(), KernelError> {
        let mut done = 0;
        while done < into.len() {
            let at = address
                .checked_add(done as u64)
                .ok_or(KernelError::NotMapped { address })?;
            let take = ((PAGE - at % PAGE) as usize).min(into.len() - done);
            let physical = self.translate(at)?;
            self.memory.read(physical, &mut into[done..done + take])?;
            done += take;
        }
        Ok(())
    }

    pub fn bytes(&self, address: u64, length: usize) -> Result<Vec<u8>, KernelError> {
        if length > MOST {
            return Err(KernelError::Corrupt {
                what: "a length",
                address,
                why: format!("{length} bytes"),
            });
        }
        let mut bytes = vec![0; length];
        self.read(address, &mut bytes)?;
        Ok(bytes)
    }

    fn array<const N: usize>(&self, address: u64) -> Result<[u8; N], KernelError> {
        let mut bytes = [0; N];
        self.read(address, &mut bytes)?;
        Ok(bytes)
    }

    pub fn u8(&self, address: u64) -> Result<u8, KernelError> {
        Ok(u8::from_le_bytes(self.array(address)?))
    }

    pub fn u16(&self, address: u64) -> Result<u16, KernelError> {
        Ok(u16::from_le_bytes(self.array(address)?))
    }

    pub fn u32(&self, address: u64) -> Result<u32, KernelError> {
        Ok(u32::from_le_bytes(self.array(address)?))
    }

    /// A 64-bit word, a pointer among them.
    pub fn u64(&self, address: u64) -> Result<u64, KernelError> {
        Ok(u64::from_le_bytes(self.array(address)?))
    }

    /// The text at `address` up to its closing zero, `most` bytes at the longest.
    pub fn text(&self, address: u64, most: usize) -> Result<String, KernelError> {
        let mut text = Vec::new();
        while text.len() < most {
            let at = address.wrapping_add(text.len() as u64);
            // To the end of the page at most: the next may not be mapped.
            let take = ((PAGE - at % PAGE) as usize).min(most - text.len()).min(64);
            let part = self.bytes(at, take)?;
            match part.iter().position(|b| *b == 0) {
                Some(end) => {
                    text.extend_from_slice(&part[..end]);
                    break;
                }
                None => text.extend_from_slice(&part),
            }
        }
        Ok(String::from_utf8_lossy(&text).into_owned())
    }
}
