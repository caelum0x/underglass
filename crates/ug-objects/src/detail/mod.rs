//! Everything about one process: who it is, what it was started with, what it
//! holds open and what it has mapped, all read from its kernel structures and
//! its own pages.

mod files;
mod maps;
mod memory;
pub mod path;
mod sockets;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, little, offset};
use crate::steady::{kernel_pointer, steady};
use crate::task::{self, Task};

pub(crate) use files::descriptors;
pub use files::{OpenFile, open_files};
pub use maps::{Mapping, mappings};
pub use memory::UserSpace;
pub use sockets::Socket;

/// Deeper than any cgroup tree a person makes.
const CGROUP_DEPTH: usize = 64;

#[derive(Debug, Clone, Serialize)]
pub struct Credentials {
    /// Real, effective, saved and file-system, as `/proc` lists them.
    pub uid: [u32; 4],
    pub gid: [u32; 4],
    pub capabilities: u64,
}

/// A namespace by its kind and the number `/proc/<pid>/ns` shows.
#[derive(Debug, Clone, Serialize)]
pub struct Namespace {
    pub kind: &'static str,
    pub number: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub task: Task,
    pub threads: u32,
    /// Its number and its parent's as its own pid namespace counts them: what
    /// a program in the same container sees. 0 for a parent outside it.
    pub namespace_pid: u32,
    pub namespace_parent: u32,
    pub credentials: Credentials,
    /// Nothing for a kernel thread, or where the pages are not in memory.
    pub command_line: Option<String>,
    pub executable: Option<String>,
    pub directory: Option<String>,
    /// Since the machine's kernel started.
    pub started_seconds: f64,
    pub namespaces: Vec<Namespace>,
    pub cgroup: Option<String>,
}

fn credentials(kernel: &Kernel, address: u64) -> Result<Credentials, KernelError> {
    let cred = Snapshot::take(kernel, "cred", address)?;
    let four = |names: [&str; 4]| -> Result<[u32; 4], KernelError> {
        let mut ids = [0; 4];
        for (id, name) in ids.iter_mut().zip(names) {
            *id = little(cred.bytes(name)?) as u32;
        }
        Ok(ids)
    };
    Ok(Credentials {
        uid: four(["uid", "euid", "suid", "fsuid"])?,
        gid: four(["gid", "egid", "sgid", "fsgid"])?,
        capabilities: little(cred.bytes("cap_effective")?),
    })
}

/// The address of the number a `struct pid` has at one depth.
fn upid(kernel: &Kernel, pid: u64, level: u64) -> Result<u64, KernelError> {
    let step = crate::snapshot::size(kernel, "upid")?;
    Ok(pid + offset(kernel, "pid", "numbers")? + level * step)
}

/// The pid namespace a `struct pid` was made in, and how deep that one is.
fn pid_space(kernel: &Kernel, pid: u64) -> Result<(u64, u64), KernelError> {
    let level = kernel.object("pid", pid)?.number("level")?.min(32);
    let at = upid(kernel, pid, level)? + offset(kernel, "upid", "ns")?;
    Ok((kernel.u64(at)?, level))
}

/// The numbers of a task and of its parent as the task's namespace counts them.
fn inside(kernel: &Kernel, task: &Snapshot<'_>) -> Result<(u32, u32), KernelError> {
    let own = task.number("thread_pid")?;
    let (space, level) = pid_space(kernel, own)?;
    let number = kernel.u32(upid(kernel, own, level)?)?;
    let parent = kernel.object("task_struct", task.number("real_parent")?)?;
    // A process is known by the number of its first thread.
    let leader = kernel.object("task_struct", parent.number("group_leader")?)?;
    let pid = leader.number("thread_pid")?;
    let seen = pid_space(kernel, pid)?.1 >= level && {
        let at = upid(kernel, pid, level)? + offset(kernel, "upid", "ns")?;
        kernel.u64(at)? == space
    };
    let parent = match seen {
        true => kernel.u32(upid(kernel, pid, level)?)?,
        false => 0,
    };
    Ok((number, parent))
}

/// The number of the namespace whose `ns_common` is at `structure.ns`.
fn number(kernel: &Kernel, structure: &str, address: u64) -> Option<u32> {
    let at = address + offset(kernel, structure, "ns.inum").ok()?;
    kernel.u32(at).ok()
}

fn namespaces(kernel: &Kernel, task: &Snapshot<'_>) -> Result<Vec<Namespace>, KernelError> {
    let mut found = Vec::new();
    let mut add = |kind, structure, address: u64| {
        if kernel_pointer(address)
            && let Some(number) = number(kernel, structure, address)
        {
            found.push(Namespace { kind, number });
        }
    };
    // A task's own pid namespace is the deepest one its number lives in.
    let pid = task.number("thread_pid")?;
    if kernel_pointer(pid) {
        add("pid", "pid_namespace", pid_space(kernel, pid)?.0);
    }
    let cred = task.number("real_cred")?;
    let user = kernel.object("cred", cred)?.number("user_ns")?;
    add("user", "user_namespace", user);
    let proxy = task.number("nsproxy")?;
    if kernel_pointer(proxy) {
        let proxy = Snapshot::take(kernel, "nsproxy", proxy)?;
        for (kind, structure, field) in [
            ("cgroup", "cgroup_namespace", "cgroup_ns"),
            ("ipc", "ipc_namespace", "ipc_ns"),
            ("mnt", "mnt_namespace", "mnt_ns"),
            ("net", "net", "net_ns"),
            ("time", "time_namespace", "time_ns"),
            ("uts", "uts_namespace", "uts_ns"),
        ] {
            add(kind, structure, proxy.number(field)?);
        }
    }
    found.sort_by_key(|n| n.kind);
    Ok(found)
}

/// The path of the task's group in the unified hierarchy.
fn cgroup(kernel: &Kernel, task: &Snapshot<'_>) -> Result<String, KernelError> {
    let set = task.number("cgroups")?;
    let group = kernel.object("css_set", set)?.number("dfl_cgrp")?;
    let mut node = kernel.object("cgroup", group)?.number("kn")?;
    let mut names = Vec::new();
    while kernel_pointer(node) && names.len() < CGROUP_DEPTH {
        let at = kernel.object("kernfs_node", node)?;
        let parent = at.number("__parent")?;
        // The root has a name of its own, which is not part of a path.
        if parent != 0 {
            names.push(kernel.text(at.number("name")?, 256)?);
        }
        node = parent;
    }
    names.reverse();
    Ok(format!("/{}", names.join("/")))
}

/// Where `fs_struct` says the task stands, or where its program was started from.
fn places(
    kernel: &Kernel,
    task: &Snapshot<'_>,
) -> (Option<path::Root>, Option<String>, Option<String>) {
    let fs = task.number("fs").unwrap_or(0);
    let root = kernel_pointer(fs)
        .then(|| path::read_path(kernel, fs + offset(kernel, "fs_struct", "root").ok()?).ok())
        .flatten();
    let directory = kernel_pointer(fs)
        .then(|| {
            let at = fs + offset(kernel, "fs_struct", "pwd").ok()?;
            let pwd = path::read_path(kernel, at).ok()?;
            path::full(kernel, pwd, root).ok()
        })
        .flatten();
    let executable = task.number("mm").ok().and_then(|mm| {
        let file = kernel
            .object("mm_struct", mm)
            .ok()?
            .number("exe_file")
            .ok()?;
        kernel_pointer(file).then(|| path::of_file(kernel, file, root).ok())?
    });
    (root, directory, executable)
}

/// Everything about the task at `address`.
pub fn detail(kernel: &Kernel, address: u64) -> Result<Detail, KernelError> {
    steady(kernel, || {
        let read = task::read_task(kernel, address)?;
        let t = Snapshot::take(kernel, "task_struct", address)?;
        let signal = t.number("signal")?;
        let threads = match kernel_pointer(signal) {
            true => kernel
                .object("signal_struct", signal)?
                .number("nr_threads")? as u32,
            false => 0,
        };
        let mm = t.number("mm")?;
        let command_line = (kernel_pointer(mm) && !read.process.kernel_thread)
            .then(|| memory::command_line(kernel, mm).ok())
            .flatten();
        let (_, directory, executable) = places(kernel, &t);
        let (namespace_pid, namespace_parent) = inside(kernel, &t).unwrap_or_default();
        Ok(Detail {
            threads,
            namespace_pid,
            namespace_parent,
            credentials: credentials(kernel, t.number("real_cred")?)?,
            command_line,
            executable,
            directory,
            started_seconds: t.number("start_boottime")? as f64 / 1e9,
            namespaces: namespaces(kernel, &t)?,
            cgroup: cgroup(kernel, &t).ok(),
            task: read,
        })
    })
}
