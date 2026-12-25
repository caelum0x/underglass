//! The BPF programs loaded into the machine's kernel: code a program put
//! there, running with the kernel's rights, which nothing inside has to show.
//! A classic filter on a socket (what a packet capture attaches) has no number
//! and stands on no list: it is found through the descriptor that holds it.

use std::collections::BTreeMap;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::detail::descriptors;
use crate::snapshot::{Snapshot, little};
use crate::steady::{kernel_pointer, steady};
use crate::task::{self, TaskView};

const SOCKET: u64 = 0o140_000;

#[derive(Debug, Clone, Serialize)]
pub struct Program {
    pub id: u32,
    /// `socket_filter`, `kprobe`, `tracing` and so on.
    pub kind: String,
    pub name: String,
    /// The kernel function it hangs on, where the program names one.
    pub attached_to: Option<String>,
    /// The links that hold it: `perf_event`, `tracing`, `xdp` and so on.
    pub links: Vec<String>,
    /// The user that loaded it.
    pub uid: Option<u32>,
    /// Since the machine's kernel started.
    pub loaded_seconds: f64,
    pub instructions: u64,
    /// Bytes of machine code it was compiled to; 0 where it is interpreted.
    pub compiled_bytes: u64,
    /// The kernel's own hash of the instructions, as `bpftool` shows it.
    pub tag: String,
}

/// The name of a value of an enumeration without its prefix, in lower case.
fn word(kernel: &Kernel, enumeration: &str, prefix: &str, value: u64) -> String {
    let names = kernel.profile().types.enums.get(enumeration);
    names
        .into_iter()
        .flatten()
        .find(|(_, v)| **v as u64 == value)
        .and_then(|(name, _)| name.strip_prefix(prefix))
        .map_or_else(|| value.to_string(), str::to_ascii_lowercase)
}

/// The kinds of link each program is held by, by the program's address.
fn links(kernel: &Kernel) -> Result<Vec<(u64, String)>, KernelError> {
    let mut found = Vec::new();
    for (_, address) in kernel.idr(kernel.symbol("link_idr")?)? {
        if !kernel_pointer(address) {
            continue;
        }
        let link = Snapshot::take(kernel, "bpf_link", address)?;
        let kind = word(
            kernel,
            "bpf_link_type",
            "BPF_LINK_TYPE_",
            link.number("type")?,
        );
        found.push((link.number("prog")?, kind));
    }
    Ok(found)
}

/// A filter made of classic instructions: it has no name, number or owner.
fn classic(kernel: &Kernel, address: u64) -> Result<Program, KernelError> {
    let program = Snapshot::take(kernel, "bpf_prog", address)?;
    let jited = program.number("jited")? != 0;
    Ok(Program {
        id: 0,
        kind: "classic_socket_filter".into(),
        name: String::new(),
        attached_to: None,
        links: Vec::new(),
        uid: None,
        loaded_seconds: 0.0,
        instructions: program.number("len")?,
        compiled_bytes: if jited {
            program.number("jited_len")?
        } else {
            0
        },
        tag: String::new(),
    })
}

fn program(kernel: &Kernel, address: u64) -> Result<Program, KernelError> {
    let program = Snapshot::take(kernel, "bpf_prog", address)?;
    let aux = Snapshot::take(kernel, "bpf_prog_aux", program.number("aux")?)?;
    let attached = aux.number("attach_func_name")?;
    let user = aux.number("user")?;
    let uid = match kernel_pointer(user) {
        true => Some(kernel.object("user_struct", user)?.number("uid")? as u32),
        false => None,
    };
    let jited = program.number("jited")? != 0;
    Ok(Program {
        id: aux.number("id")? as u32,
        kind: word(
            kernel,
            "bpf_prog_type",
            "BPF_PROG_TYPE_",
            program.number("type")?,
        ),
        name: aux.text("name")?,
        attached_to: kernel_pointer(attached)
            .then(|| kernel.text(attached, 128))
            .transpose()?,
        links: Vec::new(),
        uid,
        loaded_seconds: aux.number("load_time")? as f64 / 1e9,
        // Each instruction is 8 bytes.
        instructions: program.number("len")?,
        compiled_bytes: if jited {
            program.number("jited_len")?
        } else {
            0
        },
        tag: format!("{:016x}", little(program.bytes("tag")?).swap_bytes()),
    })
}

/// The socket a descriptor's `struct file` stands for, if it is one.
fn sock_of(kernel: &Kernel, file: u64) -> Result<Option<u64>, KernelError> {
    let file = Snapshot::take(kernel, "file", file)?;
    let mode = kernel
        .object("inode", file.number("f_inode")?)?
        .number("i_mode")?;
    if mode & 0o170_000 != SOCKET {
        return Ok(None);
    }
    let sock = kernel
        .object("socket", file.number("private_data")?)?
        .number("sk")?;
    Ok(Some(sock).filter(|s| kernel_pointer(*s)))
}

/// The filters on open sockets: the program's address and the processes that
/// hold its socket.
pub(crate) fn socket_filters(kernel: &Kernel) -> Result<BTreeMap<u64, Vec<String>>, KernelError> {
    let mut found: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for task in task::tasks(kernel, TaskView::TaskList)? {
        if task.process.pid != task.process.tgid || task.process.kernel_thread {
            continue;
        }
        let Ok(held) = Snapshot::take(kernel, "task_struct", task.process.address) else {
            continue;
        };
        for (descriptor, file) in descriptors(kernel, &held).unwrap_or_default() {
            let Ok(Some(sock)) = sock_of(kernel, file) else {
                continue;
            };
            let filter = kernel.object("sock", sock)?.number("sk_filter")?;
            if !kernel_pointer(filter) {
                continue;
            }
            let program = kernel.object("sk_filter", filter)?.number("prog")?;
            found.entry(program).or_default().push(format!(
                "socket {descriptor} of {} (pid {})",
                task.process.command, task.process.pid
            ));
        }
    }
    Ok(found)
}

/// Every loaded program: those with a number, by it, and then the filters on
/// sockets that have none.
pub fn programs(kernel: &Kernel) -> Result<Vec<Program>, KernelError> {
    steady(kernel, || {
        let links = links(kernel)?;
        let mut found = Vec::new();
        for (id, address) in kernel.idr(kernel.symbol("prog_idr")?)? {
            // A number reserved for a program still loading holds no pointer.
            if !kernel_pointer(address) {
                continue;
            }
            let Ok(mut program) = program(kernel, address) else {
                continue;
            };
            if u64::from(program.id) != id {
                continue;
            }
            program.links = links
                .iter()
                .filter(|(held, _)| *held == address)
                .map(|(_, kind)| kind.clone())
                .collect();
            found.push(program);
        }
        let numbered: Vec<u64> = kernel
            .idr(kernel.symbol("prog_idr")?)?
            .into_iter()
            .map(|(_, address)| address)
            .collect();
        for (address, holders) in socket_filters(kernel)? {
            if numbered.contains(&address) {
                continue;
            }
            let Ok(mut filter) = classic(kernel, address) else {
                continue;
            };
            filter.links = holders;
            found.push(filter);
        }
        Ok(found)
    })
}
