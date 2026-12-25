//! Who executable memory belongs to: modules, BPF programs and the kernel's
//! probes each keep a record of theirs.

use ug_kernel::{Kernel, KernelError};
use ug_mem::PAGE;

use crate::bpf;
use crate::snapshot::{Snapshot, offset};
use crate::steady::kernel_pointer;

use super::lists;

/// A pack of the BPF compiler is at most one large page.
const PACK: u64 = 2 << 20;
/// `BPF_PROG_CHUNK_SIZE`: a program's header starts on such a boundary.
const CHUNK: u64 = 64;
/// Entries of one of these lists: programs are limited by memory, far below.
const MOST: usize = 1 << 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Claim {
    pub start: u64,
    pub end: u64,
}

fn claim(start: u64, length: u64) -> Claim {
    Claim {
        start,
        end: start.saturating_add(length),
    }
}

/// The nodes of a list whose head is at `head`.
fn nodes(kernel: &Kernel, head: u64) -> Result<Vec<u64>, KernelError> {
    let mut found = Vec::new();
    let mut node = kernel.u64(head)?;
    while node != head && node != 0 {
        if found.len() >= MOST || !kernel_pointer(node) {
            return Err(KernelError::Corrupt {
                what: "a list of code",
                address: head,
                why: format!("it leads to {node:#x}"),
            });
        }
        found.push(node);
        node = kernel.u64(node)?;
    }
    Ok(found)
}

/// Everything the loaded modules hold.
fn modules(kernel: &Kernel, addresses: &[u64], claims: &mut Vec<Claim>) -> Result<(), KernelError> {
    for module in addresses {
        let Ok(memory) = lists::all_memory(kernel, *module) else {
            continue;
        };
        claims.extend(
            memory
                .into_iter()
                .map(|(base, size)| claim(base, size.next_multiple_of(PAGE))),
        );
        let thunks = offset(kernel, "module", "arch.its_pages")?;
        its(kernel, module + thunks, claims)?;
    }
    Ok(())
}

/// `struct its_array`: pages of thunks against a processor fault.
fn its(kernel: &Kernel, address: u64, claims: &mut Vec<Claim>) -> Result<(), KernelError> {
    let array = Snapshot::take(kernel, "its_array", address)?;
    let (pages, count) = (array.number("pages")?, array.number("num")?);
    if kernel_pointer(pages) {
        for index in 0..count.min(512) {
            claims.push(claim(kernel.u64(pages + 8 * index)?, PAGE));
        }
    }
    Ok(())
}

/// The images the BPF compiler registered by name, and every loaded program's
/// code with the header in front of it.
fn bpf(kernel: &Kernel, claims: &mut Vec<Claim>) -> Result<(), KernelError> {
    let link = offset(kernel, "bpf_ksym", "lnode")?;
    for node in nodes(kernel, kernel.symbol("bpf_kallsyms")?)? {
        let symbol = Snapshot::take(kernel, "bpf_ksym", node.wrapping_sub(link))?;
        let (start, end) = (symbol.number("start")?, symbol.number("end")?);
        claims.push(claim(start, end.saturating_sub(start).min(PACK)));
        claims.push(claim(start & !(CHUNK - 1), CHUNK));
    }
    let numbered = kernel.idr(kernel.symbol("prog_idr")?)?;
    let filters = bpf::socket_filters(kernel)?;
    // The kernel's own classic filter, by which it knows time-protocol packets.
    let own = match kernel.symbol("ptp_insns") {
        Ok(at) => Some(kernel.u64(at)?),
        Err(_) => None,
    };
    let held = numbered.iter().map(|(_, p)| *p).chain(filters.into_keys());
    for program in held.chain(own) {
        if !kernel_pointer(program) {
            continue;
        }
        let program = Snapshot::take(kernel, "bpf_prog", program)?;
        let code = program.number("bpf_func")?;
        let header = code & !(CHUNK - 1);
        if program.number("jited")? == 0 || !kernel_pointer(code) {
            continue;
        }
        claims.push(claim(code, program.number("jited_len")?.min(PACK)));
        let size = u64::from(kernel.u32(header).unwrap_or(0));
        claims.push(claim(header, size.clamp(CHUNK, PACK)));
    }
    Ok(())
}

/// Pages the kernel's probes copy instructions into.
fn probes(kernel: &Kernel, claims: &mut Vec<Claim>) -> Result<(), KernelError> {
    for cache in ["kprobe_insn_slots", "kprobe_optinsn_slots"] {
        let pages = kernel.symbol(cache)? + offset(kernel, "kprobe_insn_cache", "pages")?;
        for node in nodes(kernel, pages)? {
            // `struct kprobe_insn_page`: the list node, then the page.
            claims.push(claim(kernel.u64(node + 16)?, PAGE));
        }
    }
    Ok(())
}

/// Every stretch of executable memory that has an owner, lowest first.
pub fn claims(kernel: &Kernel, loaded: &[u64]) -> Result<Vec<Claim>, KernelError> {
    let mut claims = Vec::new();
    modules(kernel, loaded, &mut claims)?;
    bpf(kernel, &mut claims)?;
    probes(kernel, &mut claims)?;
    its(kernel, kernel.symbol("its_pages")?, &mut claims)?;
    claims.sort_by_key(|c| (c.start, c.end));
    Ok(claims)
}

/// The packs of the BPF compiler. Classic filters (`seccomp`, socket filters)
/// are compiled into them and are on no list of programs, so what stands in a
/// pack without an owner is counted and not called foreign.
pub fn packs(kernel: &Kernel) -> Result<Vec<Claim>, KernelError> {
    nodes(kernel, kernel.symbol("pack_list")?)?
        .into_iter()
        // `struct bpf_prog_pack`: the list node, then the memory.
        .map(|node| Ok(claim(kernel.u64(node + 16)?, PACK)))
        .collect()
}
