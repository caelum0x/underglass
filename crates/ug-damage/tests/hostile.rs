//! A made-up machine that is just enough of a kernel to be found, with the
//! broken structures a hostile guest could leave in it. Each test is a walk
//! that did not come back, or not within a second.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ug_kernel::{Kernel, KernelError};
use ug_mem::{MemError, Memory, PAGE, PageSource, Run};
use ug_profile::Profile;

const SIZE: u64 = 64 << 30;
const TWO_MIB: u64 = 2 << 20;
/// Where the test's own tables and structures stand, past the kernel image.
const TABLES: u64 = 512 << 20;
const DATA: u64 = 600 << 20;

#[derive(Default)]
struct Sparse(HashMap<u64, Box<[u8; PAGE as usize]>>);

impl Sparse {
    fn write(&mut self, at: u64, bytes: &[u8]) {
        for (i, byte) in bytes.iter().enumerate() {
            let at = at + i as u64;
            let page = self
                .0
                .entry(at - at % PAGE)
                .or_insert_with(|| Box::new([0; PAGE as usize]));
            page[(at % PAGE) as usize] = *byte;
        }
    }

    fn word(&mut self, at: u64, value: u64) {
        self.write(at, &value.to_le_bytes());
    }
}

impl PageSource for Sparse {
    fn size(&self) -> u64 {
        SIZE
    }

    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        for (i, chunk) in into.chunks_mut(PAGE as usize).enumerate() {
            match self.0.get(&(gpa + i as u64 * PAGE)) {
                Some(page) => chunk.copy_from_slice(&page[..chunk.len()]),
                None => chunk.fill(0),
            }
        }
        Ok(())
    }

    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(vec![Run {
            start: 0,
            len: SIZE,
        }])
    }
}

/// The kernel image at physical 0, not slid, mapped with 2 MiB pages.
struct Machine {
    memory: Sparse,
    profile: Arc<Profile>,
}

impl Machine {
    fn new() -> Self {
        let profile = Arc::new(ug_profile::builtin().unwrap().remove(0));
        let symbol = |name: &str| profile.symbols.address(name).unwrap();
        let offset = |s: &str, f: &str| u64::from(profile.types.field(s, f).unwrap().offset);
        let text = symbol("_text");
        let at = |name: &str| symbol(name) - text;
        let mut memory = Sparse::default();
        let top = at("init_top_pgt");
        let (upper, middle) = (TABLES, TABLES + PAGE);
        memory.word(top + ((text >> 39) & 0x1ff) * 8, upper | 3);
        memory.word(upper + ((text >> 30) & 0x1ff) * 8, middle | 3);
        for i in 0..64 {
            let entry = ((text >> 21) & 0x1ff) + i;
            memory.word(middle + entry * 8, (i * TWO_MIB) | 0x83);
        }
        memory.write(at("linux_banner"), profile.banner.as_bytes());
        memory.word(
            at("init_mm") + offset("mm_struct", "pgd"),
            symbol("init_top_pgt"),
        );
        memory.write(
            at("init_task") + offset("task_struct", "comm"),
            b"swapper/0",
        );
        Self { memory, profile }
    }

    /// The running address of physical `at`, inside the mapped image.
    fn address(&self, at: u64) -> u64 {
        self.profile.symbols.address("_text").unwrap() + at
    }

    fn offset(&self, structure: &str, field: &str) -> u64 {
        u64::from(self.profile.types.field(structure, field).unwrap().offset)
    }

    fn kernel(self) -> Kernel {
        Kernel::locate(Arc::new(Memory::new(self.memory)), self.profile).unwrap()
    }
}

/// Room for structures inside the mapped image, past what the image uses.
const FREE: u64 = 100 << 20;

fn within_a_second<T>(walk: impl FnOnce() -> T) -> T {
    let from = Instant::now();
    let value = walk();
    assert!(
        from.elapsed() < Duration::from_secs(1),
        "{:?}",
        from.elapsed()
    );
    value
}

#[test]
fn a_radix_tree_node_that_holds_itself_ends_the_walk() {
    let mut m = Machine::new();
    let (tree, node) = (FREE, FREE + PAGE);
    let entry = m.address(node) + 2;
    let head = tree + m.offset("xarray", "xa_head");
    let shift = node + m.offset("xa_node", "shift");
    let slots = node + m.offset("xa_node", "slots");
    m.memory.word(head, entry);
    m.memory.write(shift, &[6]);
    for slot in 0..64 {
        m.memory.word(slots + slot * 8, entry);
    }
    let tree = m.address(tree);
    let kernel = m.kernel();
    let walked = within_a_second(|| kernel.xarray(tree));
    assert!(
        matches!(walked, Err(KernelError::Corrupt { .. })),
        "{walked:?}"
    );
}

#[test]
fn a_maple_tree_node_that_holds_itself_ends_the_walk() {
    let mut m = Machine::new();
    let (task, mm, node, table) = (FREE, FREE + 0x10000, FREE + 0x20000, FREE + 0x30000);
    let range = m
        .profile
        .types
        .variant("maple_type", "maple_range_64")
        .unwrap() as u64;
    let entry = m.address(node) | (range << 3) | 2;
    let pointer = task + m.offset("task_struct", "mm");
    let value = m.address(mm);
    m.memory.word(pointer, value);
    let pgd = mm + m.offset("mm_struct", "pgd");
    let value = m.address(table);
    m.memory.word(pgd, value);
    let root = mm + m.offset("mm_struct", "mm_mt") + m.offset("maple_tree", "ma_root");
    m.memory.word(root, entry);
    let slots = node + m.offset("maple_range_64", "slot");
    for slot in 0..16 {
        m.memory.word(slots + slot * 8, entry);
    }
    let task = m.address(task);
    let kernel = m.kernel();
    let walked = within_a_second(|| ug_objects::detail::mappings(&kernel, task));
    assert!(walked.is_err(), "{walked:?}");
}

#[test]
fn far_more_code_than_a_kernel_loads_is_refused_unread() {
    let mut m = Machine::new();
    // 1 GiB of module space executable, every 2 MiB the same page of code.
    let space = 0xffff_ffff_c000_0000u64;
    let top = m.profile.symbols.address("init_top_pgt").unwrap()
        - m.profile.symbols.address("_text").unwrap();
    let upper = TABLES;
    let middle = TABLES + 2 * PAGE;
    m.memory.word(top + ((space >> 39) & 0x1ff) * 8, upper | 3);
    m.memory
        .word(upper + ((space >> 30) & 0x1ff) * 8, middle | 3);
    for i in 0..504 {
        m.memory.word(middle + i * 8, DATA | 0x83);
    }
    let kernel = m.kernel();
    for check in ug_objects::checks() {
        let ran = within_a_second(|| check.run(&kernel));
        assert!(ran.is_err(), "{} {ran:?}", check.name());
    }
}

#[test]
fn a_profile_that_puts_a_field_past_its_structure_is_refused() {
    let mut m = Machine::new();
    let mut profile = (*m.profile).clone();
    let desc = profile.types.structs.get_mut("prb_desc").unwrap();
    desc.fields.get_mut("text_blk_lpos").unwrap().offset = 255;
    m.profile = Arc::new(profile);
    let (ring, data) = (FREE, FREE + PAGE);
    let prb =
        m.profile.symbols.address("prb").unwrap() - m.profile.symbols.address("_text").unwrap();
    let at = m.address(ring);
    m.memory.word(prb, at);
    let descriptors = ring + m.offset("printk_ringbuffer", "desc_ring");
    let text = ring + m.offset("printk_ringbuffer", "text_data_ring");
    let at = m.address(data);
    m.memory
        .word(descriptors + m.offset("prb_desc_ring", "descs"), at);
    m.memory
        .word(descriptors + m.offset("prb_desc_ring", "infos"), at);
    m.memory.word(text + m.offset("prb_data_ring", "data"), at);
    let kernel = m.kernel();
    let read = ug_kernel::read_log(&kernel);
    assert!(matches!(read, Err(KernelError::Corrupt { .. })), "{read:?}");
}

#[test]
fn one_file_in_every_descriptor_is_read_once() {
    let mut m = Machine::new();
    let [
        task,
        files,
        table,
        slots,
        file,
        inode,
        a,
        b,
        block,
        kind,
        name,
        mount,
    ] = std::array::from_fn(|i| FREE + i as u64 * 0x100000);
    let point = |m: &mut Machine, at: u64, to: u64| {
        let value = m.address(to);
        m.memory.word(at, value);
    };
    let at = task + m.offset("task_struct", "files");
    point(&mut m, at, files);
    let at = files + m.offset("files_struct", "fdt");
    point(&mut m, at, table);
    let at = table + m.offset("fdtable", "fd");
    point(&mut m, at, slots);
    let max = table + m.offset("fdtable", "max_fds");
    m.memory.write(max, &(1u32 << 16).to_le_bytes());
    for slot in 0..1u64 << 16 {
        point(&mut m, slots + slot * 8, file);
    }
    let at = file + m.offset("file", "f_inode");
    point(&mut m, at, inode);
    let mode = inode + m.offset("inode", "i_mode");
    m.memory.write(mode, &0o100_000u16.to_le_bytes());
    let path = file + m.offset("file", "f_path");
    let at = path + m.offset("path", "mnt");
    point(&mut m, at, mount);
    let at = path + m.offset("path", "dentry");
    point(&mut m, at, a);
    // Two directory entries that are each other's parent: a path 256 names long.
    for (entry, parent) in [(a, b), (b, a)] {
        let at = entry + m.offset("dentry", "d_parent");
        point(&mut m, at, parent);
        let at = entry + m.offset("dentry", "d_sb");
        point(&mut m, at, block);
        let at = entry + m.offset("dentry", "d_name") + m.offset("qstr", "name");
        point(&mut m, at, name);
    }
    let at = block + m.offset("super_block", "s_type");
    point(&mut m, at, kind);
    let at = kind + m.offset("file_system_type", "name");
    point(&mut m, at, name);
    m.memory.write(name, b"ext4");
    let task = m.address(task);
    let kernel = m.kernel();
    let open = within_a_second(|| ug_objects::detail::open_files(&kernel, task)).unwrap();
    assert_eq!(open.len(), 1 << 16);
    assert_eq!(open[7].descriptor, 7);
}
