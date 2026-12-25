//! Where the machines come from: the host module of a virtax worker, or a
//! folder of memory dumps.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use ug_mem::{DumpSource, GuestPhys, Memory, PAGE};

/// One machine as a listing shows it, without reading any of its memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// The name of the machine's memory: the same from start to stop.
    pub key: String,
    /// The machine's id as the virtax API says it.
    pub machine: String,
    /// The layer that takes its writes now.
    pub own: String,
    pub size: u64,
    /// Pages of the own layer, in memory or put away.
    pub written_pages: u64,
}

pub trait Source: Send + Sync {
    fn list(&self) -> Result<Vec<Seen>, String>;
    /// A fresh view of the machine: nothing cached from an earlier look.
    fn open(&self, key: &str) -> Result<Arc<dyn GuestPhys>, String>;
    /// Whether a layer's name says when it was made, so that lineage can be told.
    fn dated_layers(&self) -> bool;
    fn describe(&self) -> String;
}

/// virtax names an own layer `<machine>.<nanoseconds since 1970, in hex>`.
pub fn stamp(layer: &str) -> Option<u64> {
    let (_, hex) = layer.rsplit_once('.')?;
    u64::from_str_radix(hex, 16).ok()
}

/// A folder of dumps.
pub struct Folder {
    directory: PathBuf,
}

impl Folder {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn file(&self, key: &str) -> PathBuf {
        self.directory.join(format!("{key}.mem"))
    }
}

impl Source for Folder {
    fn list(&self) -> Result<Vec<Seen>, String> {
        let failed = |error: std::io::Error| format!("{}: {error}", self.directory.display());
        let mut found = BTreeMap::new();
        for entry in std::fs::read_dir(&self.directory).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.extension().is_none_or(|e| e != "mem") {
                continue;
            }
            let Some(key) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            // A file that went between the two questions is not there.
            let Ok(metadata) = std::fs::metadata(&path) else {
                continue;
            };
            if !metadata.is_file() || metadata.len() < PAGE {
                continue;
            }
            let written = metadata
                .modified()
                .ok()
                .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_nanos());
            found.insert(
                key.to_owned(),
                Seen {
                    key: key.to_owned(),
                    machine: key.to_owned(),
                    // A file written again reads as a new layer: scan it again.
                    own: format!("{key}.{written:x}"),
                    size: metadata.len(),
                    written_pages: 0,
                },
            );
        }
        Ok(found.into_values().collect())
    }

    fn open(&self, key: &str) -> Result<Arc<dyn GuestPhys>, String> {
        let source = DumpSource::open(&self.file(key)).map_err(|e| e.to_string())?;
        Ok(Arc::new(Memory::new(source)))
    }

    fn dated_layers(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        format!("dumps in {}", self.directory.display())
    }
}

#[cfg(target_os = "linux")]
pub use virtax::Worker;

#[cfg(target_os = "linux")]
mod virtax {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::sync::{Arc, Mutex, PoisonError};

    use ug_abi::Control;
    use ug_mem::virtax::{RegionSource, regions};
    use ug_mem::{GuestPhys, Memory, Region};

    use super::{Seen, Source, stamp};

    /// The machines of this worker. The device is opened once, at the start:
    /// the sandbox forbids nothing that uses it and everything that would open
    /// another.
    pub struct Worker {
        control: Arc<Control>,
        /// The region each machine's kernel stands in, from the last listing.
        boot: Mutex<BTreeMap<String, Region>>,
    }

    impl Worker {
        pub fn open(device: &Path) -> Result<Self, String> {
            let control = Control::open_at(device).map_err(|e| e.to_string())?;
            Ok(Self {
                control: Arc::new(control),
                boot: Mutex::default(),
            })
        }
    }

    impl Source for Worker {
        fn list(&self) -> Result<Vec<Seen>, String> {
            let mut machines: BTreeMap<String, (Region, Seen)> = BTreeMap::new();
            for region in regions(&self.control).map_err(|e| e.to_string())? {
                let written = region.held_pages.saturating_add(region.away_pages);
                let seen = Seen {
                    key: region.memory.clone(),
                    machine: region.machine().to_owned(),
                    own: region.own.clone(),
                    size: region.size,
                    written_pages: written,
                };
                match machines.get_mut(&region.memory) {
                    None => {
                        machines.insert(region.memory.clone(), (region, seen));
                    }
                    // Plugged memory is a further region of the same machine. The
                    // oldest layer is the boot memory's, which holds the kernel.
                    Some((boot, whole)) => {
                        whole.size = whole.size.saturating_add(seen.size);
                        whole.written_pages = whole.written_pages.saturating_add(written);
                        if stamp(&region.own) < stamp(&boot.own) {
                            whole.own = seen.own;
                            *boot = region;
                        }
                    }
                }
            }
            let mut boot = self.boot.lock().unwrap_or_else(PoisonError::into_inner);
            boot.clear();
            let mut seen = Vec::with_capacity(machines.len());
            for (key, (region, one)) in machines {
                boot.insert(key, region);
                seen.push(one);
            }
            Ok(seen)
        }

        fn open(&self, key: &str) -> Result<Arc<dyn GuestPhys>, String> {
            let region = self
                .boot
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(key)
                .cloned()
                .ok_or_else(|| format!("{key} is not running any more"))?;
            let source =
                RegionSource::open(self.control.clone(), &region).map_err(|e| e.to_string())?;
            Ok(Arc::new(Memory::new(source)))
        }

        fn dated_layers(&self) -> bool {
            true
        }

        fn describe(&self) -> String {
            "the machines of this virtax worker".into()
        }
    }
}
