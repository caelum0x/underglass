//! From the `address_space` a cached page points to, to the name of the file.

use std::collections::HashMap;

use ug_kernel::{Kernel, KernelError};
use ug_objects::detail::path::{self, Root};
use ug_objects::snapshot::{Snapshot, offset};
use ug_objects::steady::kernel_pointer;

pub struct Files<'k> {
    kernel: &'k Kernel,
    /// Named once: a large file is many pages.
    known: HashMap<u64, Option<String>>,
}

impl<'k> Files<'k> {
    pub fn new(kernel: &'k Kernel) -> Self {
        Self {
            kernel,
            known: HashMap::new(),
        }
    }

    pub fn of_mapping(&mut self, mapping: u64) -> Option<String> {
        if let Some(known) = self.known.get(&mapping) {
            return known.clone();
        }
        let named = self.name(mapping).ok().flatten();
        self.known.insert(mapping, named.clone());
        named
    }

    fn name(&self, mapping: u64) -> Result<Option<String>, KernelError> {
        let kernel = self.kernel;
        let host = kernel.object("address_space", mapping)?.number("host")?;
        if !kernel_pointer(host) {
            return Ok(None);
        }
        let inode = Snapshot::take(kernel, "inode", host)?;
        // What claims to be a file's cache must be named back by the file.
        if inode.number("i_mapping")? != mapping {
            return Ok(None);
        }
        let block = Snapshot::take(kernel, "super_block", inode.number("i_sb")?)?;
        let kind = kernel
            .object("file_system_type", block.number("s_type")?)?
            .number("name")?;
        let kind = kernel.text(kind, 32)?;
        if kind == "bdev" {
            let device = inode.number("i_rdev")?;
            return Ok(Some(format!(
                "raw blocks of disk {}:{}",
                device >> 20,
                device & 0xf_ffff
            )));
        }
        let first = inode.number("i_dentry")?;
        if !kernel_pointer(first) {
            return Ok(Some(format!("{kind} file without a name")));
        }
        let alias = offset(kernel, "dentry", "d_u")? + offset(kernel, "dentry.d_u", "d_alias")?;
        let dentry = first.wrapping_sub(alias);
        let mount = block.number("s_mounts")?;
        // A file system mounted nowhere still names its files.
        if !kernel_pointer(mount) {
            return Ok(Some(format!("{kind}:{}", path::name(kernel, dentry)?)));
        }
        let place = Root {
            mount: mount + offset(kernel, "mount", "mnt")?,
            dentry,
        };
        let full = path::full(kernel, place, None)?;
        Ok(Some(match kind.as_str() {
            "tmpfs" | "shmem" if !full.starts_with("/dev") && !full.starts_with("/run") => {
                format!("shared memory {full}")
            }
            _ => full,
        }))
    }
}
