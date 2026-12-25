//! The disks a machine has file systems on, and the requests it has given them
//! that are not answered yet: the proof that a machine waits for its host.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, offset, variant};
use crate::steady::{kernel_pointer, steady};
use crate::task::{self, TaskView};

use super::uptime;

/// Mounts of one namespace looked at.
const MOUNTS: usize = 4096;
/// Hardware queues of one disk, and requests of one queue.
const QUEUES: u64 = 512;
const DEPTH: u64 = 4096;
/// `REQ_OP_BITS`.
const OPERATION: u64 = 0xff;

#[derive(Debug, Clone, Serialize)]
pub struct Request {
    /// `read`, `write`, `flush`, `discard` or the number of the operation.
    pub operation: String,
    pub sector: u64,
    pub bytes: u64,
    pub waited_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Disk {
    pub name: String,
    /// The file systems on it, by their type.
    pub file_systems: Vec<String>,
    /// Requests handed to the device and not answered, the oldest first.
    pub unanswered: Vec<Request>,
}

/// The `mnt_namespace` of every process, each once.
fn namespaces(kernel: &Kernel) -> Result<BTreeSet<u64>, KernelError> {
    let mut found = BTreeSet::new();
    for task in task::tasks(kernel, TaskView::TaskList)? {
        let at = task.process.address + offset(kernel, "task_struct", "nsproxy")?;
        let proxy = kernel.u64(at)?;
        if kernel_pointer(proxy) {
            found.insert(kernel.object("nsproxy", proxy)?.number("mnt_ns")?);
        }
    }
    Ok(found)
}

/// Block devices with a mounted file system, and the types mounted on each.
fn mounted(kernel: &Kernel) -> Result<BTreeMap<u64, BTreeSet<String>>, KernelError> {
    let node = offset(kernel, "mount", "mnt_node")?;
    let mut devices: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
    for namespace in namespaces(kernel)? {
        let tree = kernel.object("mnt_namespace", namespace)?.at("mounts")?;
        let mut waiting = vec![kernel.u64(tree)?];
        let mut seen = 0;
        while let Some(at) = waiting.pop() {
            if !kernel_pointer(at) || seen >= MOUNTS {
                continue;
            }
            seen += 1;
            let links = kernel.object("rb_node", at)?;
            waiting.extend([links.number("rb_left")?, links.number("rb_right")?]);
            let mount = Snapshot::take(kernel, "mount", at.wrapping_sub(node))?;
            let block = kernel.object("super_block", mount.number("mnt.mnt_sb")?)?;
            let device = block.number("s_bdev")?;
            if kernel_pointer(device) {
                let kind = kernel.object("file_system_type", block.number("s_type")?)?;
                let name = kernel.text(kind.number("name")?, 32)?;
                devices.entry(device).or_default().insert(name);
            }
        }
    }
    Ok(devices)
}

/// The `request`s of one tag set that the device has and has not answered.
fn in_flight(kernel: &Kernel, tags: u64, found: &mut BTreeSet<u64>) -> Result<(), KernelError> {
    if !kernel_pointer(tags) {
        return Ok(());
    }
    let tags = Snapshot::take(kernel, "blk_mq_tags", tags)?;
    let requests = tags.number("static_rqs")?;
    for index in 0..tags.number("nr_tags")?.min(DEPTH) {
        let request = kernel.u64(requests + 8 * index)?;
        if kernel_pointer(request) {
            found.insert(request);
        }
    }
    Ok(())
}

/// Every request a queue has ever set aside: its own, the scheduler's and the
/// one for flushes.
fn requests(kernel: &Kernel, queue: u64) -> Result<BTreeSet<u64>, KernelError> {
    let queue = Snapshot::take(kernel, "request_queue", queue)?;
    let mut found = BTreeSet::new();
    // A device without hardware queues (persistent memory) has no requests.
    let contexts = queue.number("queue_hw_ctx")?;
    if !kernel_pointer(queue.number("mq_ops")?) || !kernel_pointer(contexts) {
        return Ok(found);
    }
    for index in 0..u64::from(queue.number("nr_hw_queues")? as u32).min(QUEUES) {
        let context = kernel.u64(contexts + 8 * index)?;
        if !kernel_pointer(context) {
            continue;
        }
        let context = Snapshot::take(kernel, "blk_mq_hw_ctx", context)?;
        in_flight(kernel, context.number("tags")?, &mut found)?;
        in_flight(kernel, context.number("sched_tags")?, &mut found)?;
        let flushes = context.number("fq")?;
        if kernel_pointer(flushes) {
            found.insert(
                kernel
                    .object("blk_flush_queue", flushes)?
                    .number("flush_rq")?,
            );
        }
    }
    Ok(found)
}

fn request(kernel: &Kernel, address: u64, now: f64) -> Result<Option<Request>, KernelError> {
    let r = Snapshot::take(kernel, "request", address)?;
    if r.number("state")? != variant(kernel, "mq_rq_state", "MQ_RQ_IN_FLIGHT")? {
        return Ok(None);
    }
    let operation = r.number("cmd_flags")? & OPERATION;
    let named = ["READ", "WRITE", "FLUSH", "DISCARD", "WRITE_ZEROES"]
        .into_iter()
        .find(|name| variant(kernel, "req_op", &format!("REQ_OP_{name}")).ok() == Some(operation));
    // Stamped when handed over where statistics are kept, when made otherwise.
    let started = match r.number("io_start_time_ns")? {
        0 => r.number("start_time_ns")?,
        at => at,
    };
    Ok(Some(Request {
        operation: named.map_or_else(|| format!("operation {operation}"), str::to_ascii_lowercase),
        sector: r.number("__sector")?,
        bytes: r.number("__data_len")?,
        waited_seconds: (started > 0).then(|| (now - started as f64 / 1e9).max(0.0)),
    }))
}

/// Every disk with a file system, with what it owes an answer to.
pub fn disks(kernel: &Kernel) -> Result<Vec<Disk>, KernelError> {
    steady(kernel, || {
        let now = uptime(kernel)?;
        let mut disks = Vec::new();
        for (device, types) in mounted(kernel)? {
            let device = Snapshot::take(kernel, "block_device", device)?;
            let disk = kernel.object("gendisk", device.number("bd_disk")?)?;
            let mut unanswered = Vec::new();
            for address in requests(kernel, device.number("bd_queue")?)? {
                unanswered.extend(request(kernel, address, now).ok().flatten());
            }
            unanswered.sort_by(|a: &Request, b: &Request| {
                b.waited_seconds
                    .unwrap_or(0.0)
                    .total_cmp(&a.waited_seconds.unwrap_or(0.0))
            });
            disks.push(Disk {
                name: disk.text("disk_name")?,
                file_systems: types.into_iter().collect(),
                unanswered,
            });
        }
        disks.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(disks)
    })
}
