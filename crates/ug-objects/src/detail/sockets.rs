//! A socket behind a descriptor: what it speaks, and between which addresses.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::Serialize;
use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, little, offset};
use crate::steady::kernel_pointer;

const UNIX: u64 = 1;
const INET: u64 = 2;
const INET6: u64 = 10;
const NETLINK: u64 = 16;
const PACKET: u64 = 17;
const VSOCK: u64 = 40;
/// `sizeof_field(struct sockaddr_un, sun_path)`.
const PATH: u64 = 108;

#[derive(Debug, Clone, Serialize)]
pub struct Socket {
    pub family: String,
    /// `stream`, `datagram`, `raw` or `seqpacket`.
    pub kind: &'static str,
    /// The connection's state, where it has one.
    pub state: Option<&'static str>,
    pub local: Option<String>,
    pub remote: Option<String>,
}

fn family(number: u64) -> String {
    match number {
        UNIX => "unix".into(),
        INET => "inet".into(),
        INET6 => "inet6".into(),
        NETLINK => "netlink".into(),
        PACKET => "packet".into(),
        VSOCK => "vsock".into(),
        other => format!("family {other}"),
    }
}

fn kind(number: u64) -> &'static str {
    match number {
        1 => "stream",
        2 => "datagram",
        3 => "raw",
        5 => "seqpacket",
        _ => "other",
    }
}

/// `include/net/tcp_states.h`.
fn state(number: u64) -> Option<&'static str> {
    Some(match number {
        1 => "established",
        2 => "syn-sent",
        3 => "syn-received",
        4 => "fin-wait-1",
        5 => "fin-wait-2",
        6 => "time-wait",
        7 => "closed",
        8 => "close-wait",
        9 => "last-ack",
        10 => "listen",
        11 => "closing",
        _ => return None,
    })
}

type Ends = (Option<String>, Option<String>);

fn internet(common: &Snapshot<'_>, family: u64) -> Result<Ends, KernelError> {
    // The local port is kept in the host's order, the other one as it is sent.
    let local = common.number("skc_num")? as u16;
    let remote = (common.number("skc_dport")? as u16).swap_bytes();
    let address = |name: &str, port: u16| -> Result<String, KernelError> {
        let bytes = common.bytes(name)?;
        Ok(if family == INET {
            let four: [u8; 4] = bytes.first_chunk().copied().unwrap_or_default();
            format!("{}:{port}", Ipv4Addr::from(four))
        } else {
            let all: [u8; 16] = bytes.first_chunk().copied().unwrap_or_default();
            format!("[{}]:{port}", Ipv6Addr::from(all))
        })
    };
    let (here, there) = match family {
        INET => ("skc_rcv_saddr", "skc_daddr"),
        _ => ("skc_v6_rcv_saddr", "skc_v6_daddr"),
    };
    let connected = remote != 0;
    Ok((
        Some(address(here, local)?),
        connected.then(|| address(there, remote)).transpose()?,
    ))
}

/// The name a unix socket is bound to; `@` begins one that is not in any
/// file system.
fn unix_name(kernel: &Kernel, sock: u64) -> Result<Option<String>, KernelError> {
    let address = kernel.object("unix_sock", sock)?.number("addr")?;
    if !kernel_pointer(address) {
        return Ok(None);
    }
    let bound = kernel.object("unix_address", address)?;
    // Two bytes of family, then the path.
    let length = bound.number("len")?.saturating_sub(2).min(PATH);
    let at = bound.at("name")? + 2;
    let mut bytes = kernel.bytes(at, length as usize)?;
    match bytes.first() {
        None => return Ok(None),
        Some(0) => bytes[0] = b'@',
        Some(_) => bytes.truncate(bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())),
    }
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The file number of the socket a `sock` belongs to.
fn inode(kernel: &Kernel, sock: u64) -> Result<Option<u64>, KernelError> {
    let socket = kernel.object("sock", sock)?.number("sk_socket")?;
    if !kernel_pointer(socket) {
        return Ok(None);
    }
    // `struct socket_alloc`: the socket, and behind it its inode.
    let outer = socket.wrapping_sub(offset(kernel, "socket_alloc", "socket")?);
    let at = outer + offset(kernel, "socket_alloc", "vfs_inode.i_ino")?;
    Ok(Some(kernel.u64(at)?))
}

fn unix(kernel: &Kernel, sock: u64) -> Result<Ends, KernelError> {
    let local = unix_name(kernel, sock)?;
    let peer = kernel.object("unix_sock", sock)?.number("peer")?;
    let remote = match kernel_pointer(peer) {
        true => {
            let name = unix_name(kernel, peer)?;
            let number = inode(kernel, peer)?.map(|n| format!("socket:[{n}]"));
            name.or(number)
        }
        false => None,
    };
    Ok((local, remote))
}

fn vsock(kernel: &Kernel, sock: u64) -> Result<Ends, KernelError> {
    let socket = Snapshot::take(kernel, "vsock_sock", sock)?;
    let end = |name: &str| -> Result<Option<String>, KernelError> {
        // `struct sockaddr_vm`: the port at byte 4, the context at byte 8.
        let bytes = socket.bytes(name)?;
        let word = |at: usize| bytes.get(at..at + 4).map_or(0, little);
        let (port, context) = (word(4), word(8));
        // All ones means any, as a port and as a context.
        let any = u64::from(u32::MAX);
        let context = if context == any {
            "any".into()
        } else {
            context.to_string()
        };
        Ok((port != any).then(|| format!("cid {context} port {port}")))
    };
    Ok((end("local_addr")?, end("remote_addr")?))
}

/// The socket whose `struct socket` is at `address`.
pub fn socket(kernel: &Kernel, address: u64) -> Result<Socket, KernelError> {
    let socket = Snapshot::take(kernel, "socket", address)?;
    let sock = socket.number("sk")?;
    let common = Snapshot::take(kernel, "sock_common", sock)?;
    let number = common.number("skc_family")?;
    let (local, remote) = match number {
        INET | INET6 => internet(&common, number)?,
        UNIX => unix(kernel, sock)?,
        VSOCK => vsock(kernel, sock).unwrap_or_default(),
        _ => (None, None),
    };
    Ok(Socket {
        family: family(number),
        kind: kind(socket.number("type")?),
        state: matches!(number, INET | INET6 | UNIX | VSOCK)
            .then(|| state(common.number("skc_state").ok()?))
            .flatten(),
        local,
        remote,
    })
}
