//! The path of a file, built the way `d_path` builds it: up through the names
//! of one file system, then on from where that one is mounted.

use ug_kernel::{Kernel, KernelError};

use crate::snapshot::{Snapshot, offset};
use crate::steady::kernel_pointer;

/// More names than a path a program can have made.
const DEEPEST: usize = 256;

/// A place in the tree of mounts: `struct path`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Root {
    pub mount: u64,
    pub dentry: u64,
}

pub fn read_path(kernel: &Kernel, address: u64) -> Result<Root, KernelError> {
    let path = Snapshot::take(kernel, "path", address)?;
    Ok(Root {
        mount: path.number("mnt")?,
        dentry: path.number("dentry")?,
    })
}

/// The name a directory entry has in its parent.
pub fn name(kernel: &Kernel, dentry: u64) -> Result<String, KernelError> {
    let entry = Snapshot::take(kernel, "dentry", dentry)?;
    let length = entry.number("d_name.len")?.min(255) as usize;
    let at = entry.number("d_name.name")?;
    Ok(String::from_utf8_lossy(&kernel.bytes(at, length)?).into_owned())
}

/// Removed from its directory while something still holds it.
fn unlinked(entry: &Snapshot<'_>) -> Result<bool, KernelError> {
    let hash = entry.bytes("d_hash")?;
    let parent = entry.number("d_parent")?;
    Ok(parent != entry.address() && hash.get(8..16).is_some_and(|p| p.iter().all(|b| *b == 0)))
}

/// The path of `place` as seen from `root`, or from the root of all mounts.
pub fn full(kernel: &Kernel, place: Root, root: Option<Root>) -> Result<String, KernelError> {
    let mount_at = offset(kernel, "mount", "mnt")?;
    let mut place = place;
    let mut names = Vec::new();
    let mut deleted = false;
    for step in 0..DEEPEST {
        if Some(place) == root || !kernel_pointer(place.dentry) || !kernel_pointer(place.mount) {
            break;
        }
        let entry = Snapshot::take(kernel, "dentry", place.dentry)?;
        let top = kernel.object("vfsmount", place.mount)?.number("mnt_root")?;
        if place.dentry == top {
            // The top of one file system: go on where it is mounted.
            let mount = kernel.object("mount", place.mount.wrapping_sub(mount_at))?;
            let above = mount.number("mnt_parent")?;
            if above == mount.address() {
                break;
            }
            place = Root {
                mount: above + mount_at,
                dentry: mount.number("mnt_mountpoint")?,
            };
            continue;
        }
        let parent = entry.number("d_parent")?;
        if parent == place.dentry {
            break;
        }
        deleted |= step == 0 && unlinked(&entry)?;
        names.push(name(kernel, place.dentry)?);
        place.dentry = parent;
    }
    names.reverse();
    let mut path = format!("/{}", names.join("/"));
    if deleted {
        path.push_str(" (deleted)");
    }
    Ok(path)
}

/// The path of an open or mapped `struct file`.
pub fn of_file(kernel: &Kernel, file: u64, root: Option<Root>) -> Result<String, KernelError> {
    let at = file + offset(kernel, "file", "f_path")?;
    full(kernel, read_path(kernel, at)?, root)
}
