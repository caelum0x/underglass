//! Which processes have which frames: every page table of every address space,
//! walked from the top, the user half only.

use std::collections::{HashMap, HashSet};

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;
use ug_objects::detail::{self, Mapping};
use ug_objects::snapshot::little;
use ug_objects::steady::kernel_pointer;
use ug_objects::task::{self, TaskView};

use crate::frames::Frames;

const PRESENT: u64 = 1;
const LARGE: u64 = 1 << 7;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
/// Table pages one address space is walked through: 64 GiB mapped by 4 KiB pages.
const MOST_TABLES: usize = 1 << 15;
/// Processes named for one frame: a shared library is in all of them.
const MOST_NAMED: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Process {
    pub pid: u32,
    pub command: String,
}

#[derive(Default)]
pub struct Users {
    frames: HashMap<usize, Vec<Process>>,
    parts: HashMap<usize, u32>,
    names: Vec<String>,
}

/// One leaf of a page table: a stretch of user addresses and the memory behind it.
struct Leaf {
    address: u64,
    physical: u64,
    length: u64,
}

fn walk(
    kernel: &Kernel,
    table: u64,
    shift: u32,
    base: u64,
    left: &mut usize,
    found: &mut Vec<Leaf>,
) -> Result<(), KernelError> {
    if *left == 0 {
        return Ok(());
    }
    *left -= 1;
    let mut bytes = vec![0; PAGE as usize];
    match kernel.memory().read(table, &mut bytes) {
        Ok(()) => {}
        // A table that is not in memory maps nothing.
        Err(ug_mem::MemError::OutOfRange { .. }) => return Ok(()),
        Err(other) => return Err(other.into()),
    }
    let top = shift >= 39;
    // The upper half of the top table is the kernel's, the same in every space.
    let entries = if top && shift == 12 + 9 * (u32::from(kernel.bases().levels) - 1) {
        256
    } else {
        512
    };
    for (index, word) in bytes.as_chunks::<8>().0.iter().take(entries).enumerate() {
        let entry = little(word);
        if entry & PRESENT == 0 {
            continue;
        }
        let address = base + ((index as u64) << shift);
        if shift == 12 || ((shift == 30 || shift == 21) && entry & LARGE != 0) {
            let length = 1u64 << shift;
            found.push(Leaf {
                address,
                physical: entry & ADDRESS & !(length - 1),
                length,
            });
        } else {
            walk(kernel, entry & ADDRESS, shift - 9, address, left, found)?;
        }
    }
    Ok(())
}

/// The last name of a path.
fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What a program would call the range an address lies in.
fn part_name(mapping: Option<&Mapping>) -> String {
    match mapping {
        Some(m) => match &m.name {
            Some(name) if name.starts_with('[') => name.trim_matches(['[', ']']).to_owned(),
            Some(name) => format!("data of {}", base_name(name)),
            None => "anonymous".to_owned(),
        },
        None => "anonymous".to_owned(),
    }
}

impl Users {
    /// The processes that map this frame, the first few.
    pub fn of(&self, frame: usize) -> &[Process] {
        self.frames.get(&frame).map_or(&[], Vec::as_slice)
    }

    /// The range of the first of them that holds it: `heap`, `stack` and the like.
    pub fn part(&self, frame: usize) -> &str {
        self.parts
            .get(&frame)
            .and_then(|at| self.names.get(*at as usize))
            .map_or("anonymous", String::as_str)
    }

    pub fn walk(kernel: &Kernel, frames: &Frames) -> Result<Self, KernelError> {
        let mut users = Users::default();
        let mut interned: HashMap<String, u32> = HashMap::new();
        let mut spaces = HashSet::new();
        let levels = u32::from(kernel.bases().levels);
        let mut tasks = task::tasks(kernel, TaskView::TaskList)?;
        tasks.retain(|t| t.process.pid == t.process.tgid && !t.process.kernel_thread);
        for task in tasks {
            let at = task.process.address;
            let Ok(mm) = kernel
                .object("task_struct", at)
                .and_then(|t| t.number("mm"))
            else {
                continue;
            };
            // Threads and a vfork child share one space: it is walked once.
            if !kernel_pointer(mm) || !spaces.insert(mm) {
                continue;
            }
            let Ok(top) = kernel
                .object("mm_struct", mm)
                .and_then(|m| m.number("pgd"))
                .and_then(|pgd| kernel.translate(pgd))
            else {
                continue;
            };
            let mappings = detail::mappings(kernel, at).unwrap_or_default();
            let mut leaves = Vec::new();
            let mut left = MOST_TABLES;
            walk(
                kernel,
                top,
                12 + 9 * (levels - 1),
                0,
                &mut left,
                &mut leaves,
            )?;
            let process = Process {
                pid: task.process.pid,
                command: task.process.command.clone(),
            };
            for leaf in leaves {
                let inside = mappings.partition_point(|m| m.end <= leaf.address);
                let mapping = mappings.get(inside).filter(|m| m.start <= leaf.address);
                let name = part_name(mapping);
                let part = *interned.entry(name).or_insert_with_key(|name| {
                    users.names.push(name.clone());
                    users.names.len() as u32 - 1
                });
                let first = (leaf.physical / PAGE) as usize;
                let after = first + (leaf.length / PAGE) as usize;
                for frame in first..after.min(frames.pages.len()) {
                    let named = users.frames.entry(frame).or_default();
                    if named.is_empty() {
                        users.parts.insert(frame, part);
                    }
                    if named.len() < MOST_NAMED && !named.contains(&process) {
                        named.push(process.clone());
                    }
                }
            }
        }
        Ok(users)
    }
}
