//! A flat file of guest physical memory: byte `n` of the file is address `n`,
//! as QEMU's `pmemsave 0 <size>` and `underglass dump` write it.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

use serde::Serialize;

use crate::PAGE;
use crate::error::MemError;
use crate::memory::GuestPhys;
use crate::run::Run;
use crate::source::PageSource;

const AT_ONCE: u64 = 4 << 20;

#[derive(Debug)]
pub struct DumpSource {
    file: File,
    path: String,
    size: u64,
}

impl DumpSource {
    pub fn open(path: &Path) -> Result<Self, MemError> {
        let shown = path.display().to_string();
        let failed = |source| MemError::File {
            path: shown.clone(),
            source,
        };
        let file = File::open(path).map_err(failed)?;
        let size = file.metadata().map_err(failed)?.len() / PAGE * PAGE;
        if size == 0 {
            return Err(MemError::NotADump(shown));
        }
        Ok(Self {
            file,
            path: shown,
            size,
        })
    }
}

impl PageSource for DumpSource {
    fn size(&self) -> u64 {
        self.size
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        self.file
            .read_exact_at(into, gpa)
            .map_err(|source| MemError::File {
                path: self.path.clone(),
                source,
            })
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(vec![Run {
            start: 0,
            len: self.size,
        }])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DumpSummary {
    pub bytes: u64,
    /// Bytes of pages that are not all zeros; only these take room on disk.
    pub held_bytes: u64,
}

/// Writes a machine's memory to `path` as a sparse flat file, readable by its
/// owner only: it holds whatever secrets the machine holds.
pub fn write_dump(memory: &dyn GuestPhys, path: &Path) -> Result<DumpSummary, MemError> {
    use std::os::unix::fs::OpenOptionsExt;

    let failed = |source| MemError::File {
        path: path.display().to_string(),
        source,
    };
    let file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(failed)?;
    let size = memory.size();
    file.set_len(size).map_err(failed)?;
    let mut buffer = vec![0; AT_ONCE as usize];
    let mut held = 0;
    let mut at = 0;
    while at < size {
        let take = AT_ONCE.min(size - at);
        let chunk = &mut buffer[..take as usize];
        // The hole below 4 GiB of a large machine stays a hole in the file.
        match memory.read(at, chunk) {
            Ok(()) => {
                for (index, page) in chunk.chunks(PAGE as usize).enumerate() {
                    if page.iter().any(|b| *b != 0) {
                        file.write_all_at(page, at + index as u64 * PAGE)
                            .map_err(failed)?;
                        held += page.len() as u64;
                    }
                }
            }
            Err(MemError::OutOfRange { .. }) => {}
            Err(other) => return Err(other),
        }
        at += take;
    }
    Ok(DumpSummary {
        bytes: size,
        held_bytes: held,
    })
}
