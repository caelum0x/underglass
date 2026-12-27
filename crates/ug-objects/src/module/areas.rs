//! Executable memory against its owners. What is left over is code that
//! somebody put there and no record names; where a `struct module` still
//! describes it, that module has taken itself out of the lists.

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

use crate::snapshot::offset;
use crate::steady::kernel_pointer;

use super::lists;
use super::owners::{self, Claim};
use super::pages::{self, MODULE_SPACE, Range};

/// What the kernel fills unused executable memory with: `int3`, or nothing.
const FILLER: [u8; 2] = [0xcc, 0x00];
/// Bytes of code closer together than this belong to one stretch.
const GAP: u64 = 256;
/// Executable memory read in one look. The code of loaded modules and BPF
/// programs is megabytes; far more is a broken page table, and reading a
/// gigabyte of it would take seconds.
const MOST_CODE: u64 = 256 << 20;
/// Data pages searched for a hidden module's record: 64 MiB.
const MOST_DATA_PAGES: usize = 1 << 14;
/// Pointers to module code kept from that search, and stretches searched for.
const MOST_CANDIDATES: usize = 1 << 14;
const MOST_CARVED: usize = 64;

/// Code that nothing on record owns.
#[derive(Debug, Clone, Serialize)]
pub struct Stretch {
    pub start: u64,
    pub length: u64,
    /// Bytes of it that are not filler.
    pub bytes: u64,
    /// It stands in a pack of the BPF compiler, where classic filters are.
    pub in_bpf_pack: bool,
    /// The `struct module` found to describe it.
    pub module: Option<u64>,
}

/// All executable memory loaded after boot, and what of it has no owner.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Code {
    /// Bytes mapped as executable.
    pub executable: u64,
    pub unowned: Vec<Stretch>,
    /// Modules that still hold code, whether a list names them or not.
    pub modules: Vec<u64>,
}

/// The parts of `range` that no claim covers. `claims` are sorted by start.
fn uncovered(range: Range, claims: &[Claim]) -> Vec<Range> {
    let mut left = Vec::new();
    let mut at = range.start;
    for claim in claims {
        if claim.start >= range.end {
            break;
        }
        if claim.end <= at {
            continue;
        }
        if claim.start > at {
            left.push(Range {
                start: at,
                end: claim.start,
            });
        }
        at = claim.end;
        if at >= range.end {
            break;
        }
    }
    if at < range.end {
        left.push(Range {
            start: at,
            end: range.end,
        });
    }
    left
}

/// Adds the code among `bytes`, which stand at `start`, to the stretches.
fn gather(start: u64, bytes: &[u8], in_bpf_pack: bool, found: &mut Vec<Stretch>) {
    for (index, _) in bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| !FILLER.contains(b))
    {
        let at = start + index as u64;
        match found.last_mut() {
            Some(s) if at - (s.start + s.length) < GAP && s.in_bpf_pack == in_bpf_pack => {
                s.length = at + 1 - s.start;
                s.bytes += 1;
            }
            _ => found.push(Stretch {
                start: at,
                length: 1,
                bytes: 1,
                in_bpf_pack,
                module: None,
            }),
        }
    }
}

fn unowned(
    kernel: &Kernel,
    ranges: &[Range],
    claims: &[Claim],
    packs: &[Claim],
) -> Result<Vec<Stretch>, KernelError> {
    let mut found = Vec::new();
    let mut page = vec![0; PAGE as usize];
    for range in ranges {
        for hole in uncovered(*range, claims) {
            let mut at = hole.start;
            while at < hole.end {
                let take = (PAGE - at % PAGE).min(hole.end - at) as usize;
                // Freed between the walk of the tables and now.
                if kernel.read(at, &mut page[..take]).is_ok() {
                    let packed = packs.iter().any(|p| (p.start..p.end).contains(&at));
                    gather(at, &page[..take], packed, &mut found);
                }
                at += take as u64;
            }
        }
    }
    Ok(found)
}

/// The words of the data mapped where modules live that point at a page where
/// code could stand, with where each was found. The data is read once, however
/// many stretches are looked for.
fn pointers(kernel: &Kernel, data: &[Range]) -> Vec<(u64, u64)> {
    let mut found = Vec::new();
    let mut page = vec![0; PAGE as usize];
    let starts = data
        .iter()
        .flat_map(|range| (range.start..range.end).step_by(PAGE as usize));
    for start in starts.take(MOST_DATA_PAGES) {
        if kernel.read(start, &mut page).is_err() {
            continue;
        }
        for (index, word) in page.as_chunks::<8>().0.iter().enumerate() {
            let value = u64::from_le_bytes(*word);
            if value >= MODULE_SPACE.0 && value % PAGE == 0 && found.len() < MOST_CANDIDATES {
                found.push((value, start + 8 * index as u64));
            }
        }
    }
    found
}

/// Looks for a `struct module` whose code holds `stretch`, among the words that
/// point near it: its first memory's base points at the code.
fn carve(
    kernel: &Kernel,
    pointers: &[(u64, u64)],
    stretch: &Stretch,
) -> Result<Option<u64>, KernelError> {
    let base_at = offset(kernel, "module", "mem")? + offset(kernel, "module_memory", "base")?;
    let near = stretch.start.saturating_sub(16 << 20)..=stretch.start;
    for (_, at) in pointers.iter().filter(|(value, _)| near.contains(value)) {
        let candidate = at.wrapping_sub(base_at);
        let holds = lists::read(kernel, candidate).is_ok_and(|found| {
            let m = found.module;
            (m.text..m.text.saturating_add(m.text_size)).contains(&stretch.start)
        });
        if holds {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

pub fn code(kernel: &Kernel) -> Result<Code, KernelError> {
    let ranges = pages::loaded_code(kernel)?;
    let executable = ranges.iter().map(|r| r.end - r.start).sum::<u64>();
    if executable > MOST_CODE {
        return Err(KernelError::Corrupt {
            what: "the page tables",
            address: ranges.first().map_or(0, |r| r.start),
            why: format!("{executable} bytes of code loaded after boot"),
        });
    }
    // The owners are asked after the pages: what was loaded meanwhile is not
    // in the pages looked at.
    let mut known = lists::list(kernel)?;
    for more in [lists::kset(kernel)?, lists::tree(kernel)?] {
        for module in more {
            if !known.contains(&module) {
                known.push(module);
            }
        }
    }
    let claims = owners::claims(kernel, &known)?;
    let mut unowned = unowned(kernel, &ranges, &claims, &owners::packs(kernel)?)?;
    let mut modules: Vec<u64> = known
        .iter()
        .copied()
        .filter(|module| {
            lists::read(kernel, *module).is_ok_and(|found| {
                let text = found.module.text;
                ranges.iter().any(|r| (r.start..r.end).contains(&text))
            })
        })
        .collect();
    let data = match unowned.iter().any(|s| !s.in_bpf_pack) {
        true => pages::mapped(kernel, MODULE_SPACE, false)?,
        false => Vec::new(),
    };
    let data = pointers(kernel, &data);
    for stretch in unowned
        .iter_mut()
        .filter(|s| !s.in_bpf_pack)
        .take(MOST_CARVED)
    {
        stretch.module = carve(kernel, &data, stretch)?.filter(|m| kernel_pointer(*m));
        if let Some(module) = stretch.module
            && !modules.contains(&module)
        {
            modules.push(module);
        }
    }
    Ok(Code {
        executable,
        unowned,
        modules,
    })
}

/// The modules that have executable code, found by the code.
pub(super) fn modules(kernel: &Kernel) -> Result<Vec<u64>, KernelError> {
    Ok(code(kernel)?.modules)
}

#[cfg(test)]
mod tests {
    use super::{Claim, Range, gather, uncovered};

    /// A hole missed hides code; a hole too wide accuses an owner's own code.
    #[test]
    fn what_no_claim_covers_is_left_and_filler_is_not_code() {
        let claims =
            [(0, 20), (30, 40), (35, 50), (90, 200)].map(|(start, end)| Claim { start, end });
        let left = uncovered(
            Range {
                start: 10,
                end: 100,
            },
            &claims,
        );
        assert_eq!(
            left,
            [Range { start: 20, end: 30 }, Range { start: 50, end: 90 }]
        );
        let mut found = Vec::new();
        gather(
            1000,
            &[0xcc, 0x55, 0x48, 0xcc, 0x00, 0xc3, 0xcc],
            false,
            &mut found,
        );
        assert_eq!(
            (found[0].start, found[0].length, found[0].bytes),
            (1001, 5, 3)
        );
        assert_eq!(found.len(), 1);
    }
}
