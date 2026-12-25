//! A running machine on this worker, read through the host module. Nothing runs
//! in it and it is not paused; a read is therefore not one instant's picture.

use std::sync::Arc;

use ug_abi::{Control, Name, PAGE_SIZE};

use crate::error::MemError;
use crate::map::PhysMap;
use crate::region::Region;
use crate::run::Run;
use crate::source::PageSource;

/// Every machine on the worker.
pub fn regions(control: &Control) -> Result<Vec<Region>, MemError> {
    Ok(control
        .regions()?
        .into_iter()
        // A region without a memory is one being made: no machine runs on it.
        .filter(|r| !r.memory.is_empty())
        .map(|r| Region {
            memory: r.memory.text(),
            region: r.region.text(),
            own: r.own.text(),
            size: r.size,
            held_pages: r.held,
            away_pages: r.away,
            taken: r.taken != 0,
            mapped: r.mapped != 0,
        })
        .collect())
}

/// One machine's memory.
pub struct RegionSource {
    control: Arc<Control>,
    region: Name,
    own: Name,
    memory: String,
    map: PhysMap,
}

impl RegionSource {
    pub fn open(control: Arc<Control>, region: &Region) -> Result<Self, MemError> {
        Ok(Self {
            region: Name::new(&region.region)?,
            own: Name::new(&region.own)?,
            memory: region.memory.clone(),
            map: PhysMap::x86(region.size),
            control,
        })
    }
}

impl PageSource for RegionSource {
    fn size(&self) -> u64 {
        self.map.top()
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        let len = into.len() as u64;
        let mut covered = 0;
        for part in self.map.parts(gpa, len) {
            let at = (part.gpa - gpa) as usize;
            self.control.read(
                &self.region,
                part.offset,
                &mut into[at..at + part.len as usize],
            )?;
            covered += part.len;
        }
        if covered == len {
            Ok(())
        } else {
            Err(MemError::OutOfRange { gpa, len })
        }
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        // After a capture the old own layer lives on as a shared one and would
        // still answer: the listing says which layer takes the writes now.
        let listed = self.control.regions()?;
        let now = listed
            .iter()
            .find(|r| r.region == self.region)
            .ok_or_else(|| MemError::NoSuchMachine(self.memory.clone()))?;
        if now.own != self.own {
            return Err(MemError::OwnLayerChanged(self.memory.clone()));
        }
        let runs = self.control.holds(&self.own)?;
        Ok(self.map.to_gpa(runs.into_iter().map(|r| Run {
            start: r.from / PAGE_SIZE * PAGE_SIZE,
            len: r.size,
        })))
    }
}
