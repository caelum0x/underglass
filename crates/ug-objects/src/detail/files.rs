//! What a process holds open: its table of descriptors, and what stands behind
//! each of them.

use std::collections::HashMap;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, little, offset};
use crate::steady::{kernel_pointer, steady};

use super::path::{self, Root};
use super::sockets::{self, Socket};

/// Descriptors looked at: the kernel's usual hard limit.
const MOST: u64 = 1 << 16;

const KIND: u64 = 0o170_000;

#[derive(Debug, Clone, Serialize)]
pub struct OpenFile {
    pub descriptor: u32,
    /// `file`, `directory`, `device`, `pipe`, `socket` or `anonymous`.
    pub kind: &'static str,
    /// What `/proc/<pid>/fd` points to.
    pub target: String,
    /// The `O_` flags it was opened with.
    pub flags: u32,
    pub position: i64,
    pub socket: Option<Socket>,
}

fn kind(mode: u64) -> &'static str {
    match mode & KIND {
        0o140_000 => "socket",
        0o100_000 => "file",
        0o040_000 => "directory",
        0o060_000 | 0o020_000 => "device",
        0o010_000 => "pipe",
        _ => "anonymous",
    }
}

/// The type of the file system a directory entry belongs to.
fn file_system(kernel: &Kernel, dentry: u64) -> Result<String, KernelError> {
    let block = kernel.object("dentry", dentry)?.number("d_sb")?;
    let kind = kernel.object("super_block", block)?.number("s_type")?;
    let name = kernel.object("file_system_type", kind)?.number("name")?;
    kernel.text(name, 32)
}

/// A namespace held open, as `/proc` names it: `net:[4026531833]`.
fn namespace(kernel: &Kernel, address: u64) -> Result<String, KernelError> {
    let space = kernel.object("ns_common", address)?;
    let operations = kernel.object("proc_ns_operations", space.number("ops")?)?;
    let name = kernel.text(operations.number("name")?, 32)?;
    Ok(format!("{name}:[{}]", space.number("inum")?))
}

fn open_file(
    kernel: &Kernel,
    descriptor: u32,
    address: u64,
    root: Option<Root>,
) -> Result<OpenFile, KernelError> {
    let file = Snapshot::take(kernel, "file", address)?;
    let inode = Snapshot::take(kernel, "inode", file.number("f_inode")?)?;
    let mut kind = kind(inode.number("i_mode")?);
    let number = inode.number("i_ino")?;
    let mut socket = None;
    let target = match kind {
        "socket" => {
            socket = sockets::socket(kernel, file.number("private_data")?).ok();
            format!("socket:[{number}]")
        }
        "pipe" => format!("pipe:[{number}]"),
        _ => {
            let place = path::read_path(kernel, file.at("f_path")?)?;
            match file_system(kernel, place.dentry)?.as_str() {
                // Files of no file system a person sees: eventfd, BPF and the like.
                "anon_inodefs" => {
                    kind = "anonymous";
                    format!("anon_inode:{}", path::name(kernel, place.dentry)?)
                }
                "nsfs" => {
                    kind = "anonymous";
                    namespace(kernel, inode.number("i_private")?)?
                }
                _ => path::full(kernel, place, root)?,
            }
        }
    };
    Ok(OpenFile {
        descriptor,
        kind,
        target,
        flags: file.number("f_flags")? as u32,
        position: file.signed("f_pos")?,
        socket,
    })
}

fn root(kernel: &Kernel, task: &Snapshot<'_>) -> Option<Root> {
    let fs = task.number("fs").ok().filter(|fs| kernel_pointer(*fs))?;
    path::read_path(kernel, fs + offset(kernel, "fs_struct", "root").ok()?).ok()
}

/// The descriptors a task has open and the `struct file` behind each.
pub(crate) fn descriptors(
    kernel: &Kernel,
    task: &Snapshot<'_>,
) -> Result<Vec<(u32, u64)>, KernelError> {
    let files = task.number("files")?;
    if !kernel_pointer(files) {
        return Ok(Vec::new());
    }
    let table = kernel.object("files_struct", files)?.number("fdt")?;
    let table = Snapshot::take(kernel, "fdtable", table)?;
    let length = table.number("max_fds")?.min(MOST);
    let slots = kernel.bytes(table.number("fd")?, length as usize * 8)?;
    let found = slots.as_chunks::<8>().0.iter().enumerate();
    Ok(found
        .map(|(descriptor, word)| (descriptor as u32, little(word)))
        .filter(|(_, file)| kernel_pointer(*file))
        .collect())
}

/// The open descriptors of the task at `address`, in order.
pub fn open_files(kernel: &Kernel, address: u64) -> Result<Vec<OpenFile>, KernelError> {
    steady(kernel, || {
        let task = Snapshot::take(kernel, "task_struct", address)?;
        let root = root(kernel, &task);
        // Descriptors often share one `struct file`, and a broken table names one
        // in all of its 65,536 slots: each is read once.
        let mut read: HashMap<u64, Option<OpenFile>> = HashMap::new();
        Ok(descriptors(kernel, &task)?
            .into_iter()
            // One descriptor that changes under the reader does not lose the rest.
            .filter_map(|(descriptor, file)| {
                let found = read
                    .entry(file)
                    .or_insert_with(|| open_file(kernel, descriptor, file, root).ok());
                found.clone().map(|open| OpenFile { descriptor, ..open })
            })
            .collect())
    })
}
