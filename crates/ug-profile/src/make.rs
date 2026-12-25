//! Making a profile from the pinned image, BTF of the same configuration, and
//! the configuration itself.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::btf;
use crate::bzimage;
use crate::elf;
use crate::error::ProfileError;
use crate::kallsyms;
use crate::profile::{FORMAT, Profile};
use crate::symbols::Symbols;

/// What finding the kernel, its log and its console cannot do without.
pub const REQUIRED_SYMBOLS: &[&str] = &[
    "_text",
    "_etext",
    "linux_banner",
    "init_task",
    "init_mm",
    "init_top_pgt",
    "init_uts_ns",
    "prb",
    "serial8250_reg",
    "jiffies_64",
];

pub const REQUIRED_TYPES: &[(&str, &str)] = &[
    ("task_struct", "comm"),
    ("task_struct", "tasks"),
    ("mm_struct", "pgd"),
    ("printk_ringbuffer", "desc_ring"),
    ("prb_desc_ring", "descs"),
    ("prb_data_ring", "data"),
    ("prb_desc", "state_var"),
    ("printk_info", "text_len"),
    ("uart_driver", "state"),
    ("uart_state", "port"),
    ("tty_port", "xmit_buf"),
    ("uts_namespace", "name"),
];

/// Labels of padding and export records: 90,000 names nothing is ever asked by.
const UNUSED: &[&str] = &[
    "__pfx_",
    "__cfi_",
    "__kstrtab",
    "__ksymtab",
    "__kcrctab",
    "__tpstrtab",
    "__UNIQUE_ID",
    "__TRACE_SYSTEM",
];

/// The configuration values kept in a profile.
const CONFIG: &[&str] = &["CONFIG_HZ", "CONFIG_NR_CPUS", "CONFIG_LOG_BUF_SHIFT"];

fn config_values(config: &str) -> BTreeMap<String, String> {
    config
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| CONFIG.contains(name))
        .map(|(name, value)| (name.to_owned(), value.trim_matches('"').to_owned()))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The text of `linux_banner` in the image, up to its closing zero.
fn banner(vmlinux: &[u8], address: u64) -> Result<String, ProfileError> {
    let from = elf::loaded(vmlinux, address)?
        .ok_or_else(|| ProfileError::Image("linux_banner is not in the image".into()))?;
    let text = from.split(|b| *b == 0).next().unwrap_or_default();
    match std::str::from_utf8(text) {
        Ok(text) if text.starts_with("Linux version ") => Ok(text.to_owned()),
        _ => Err(ProfileError::Image(
            "linux_banner does not hold the kernel's banner".into(),
        )),
    }
}

/// `image` is a `bzImage` or a `vmlinux`; `types` is BTF or an ELF file with
/// a `.BTF` section; `config` is the kernel's `.config`.
pub fn make(image: &[u8], types: &[u8], config: &str) -> Result<Profile, ProfileError> {
    let unpacked;
    let vmlinux = if bzimage::is_bzimage(image) {
        unpacked = bzimage::unpack(image)?;
        &unpacked
    } else {
        image
    };
    if !elf::is_elf(vmlinux) {
        return Err(ProfileError::Image("no ELF kernel in it".into()));
    }
    let mut symbols = kallsyms::decode(vmlinux)?;
    symbols.retain(|s| !UNUSED.iter().any(|prefix| s.name.starts_with(prefix)));
    let symbols = Symbols::new(symbols);
    let types = btf::parse(types)?;
    let mut missing: Vec<String> = REQUIRED_SYMBOLS
        .iter()
        .filter(|name| symbols.get(name).is_none())
        .map(|name| (*name).to_owned())
        .collect();
    missing.extend(
        REQUIRED_TYPES
            .iter()
            .filter(|(structure, field)| types.field(structure, field).is_none())
            .map(|(structure, field)| format!("{structure}.{field}")),
    );
    if !missing.is_empty() {
        return Err(ProfileError::Missing(missing.join(", ")));
    }
    let banner = banner(vmlinux, symbols.address("linux_banner").unwrap_or(0))?;
    let release = banner
        .split_whitespace()
        .nth(2)
        .unwrap_or("unknown")
        .to_owned();
    Ok(Profile {
        format: FORMAT,
        release,
        banner,
        image_sha256: hex(&Sha256::digest(image)),
        config: config_values(config),
        symbols,
        types,
    })
}
