//! A machine built by hand: the kernel loaded at one random place and running
//! at another, its page tables, and a log ring with a record that wraps.

use std::collections::BTreeMap;
use std::sync::Arc;

use ug_kernel::{Kernel, KernelError, read_log};
use ug_mem::{MemError, Memory, PageSource, Run};
use ug_profile::{Field, Layout, Profile, Symbol, Symbols, TypeTable};

const TEXT: u64 = 0xffff_ffff_8100_0000;
const BASE: u64 = 0x60_0000;
const SLIDE: u64 = 0x1a40_0000;
const BANNER: &str = "Linux version 6.18.66 (test)\n";

struct Ram(Vec<u8>);

impl Ram {
    fn put(&mut self, at: u64, bytes: &[u8]) {
        self.0[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    }
    fn word(&mut self, at: u64, word: u64) {
        self.put(at, &word.to_le_bytes());
    }
}

impl PageSource for Ram {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        into.copy_from_slice(&self.0[gpa as usize..gpa as usize + into.len()]);
        Ok(())
    }
    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(Vec::new())
    }
}

fn layout(size: u32, fields: &[(&str, u32, u32, &str)]) -> Layout {
    let fields = fields.iter().map(|(name, offset, size, ty)| {
        let field = Field {
            offset: *offset,
            size: *size,
            ty: (*ty).into(),
            bits: None,
        };
        ((*name).to_owned(), field)
    });
    Layout {
        size,
        fields: fields.collect(),
    }
}

fn profile() -> Profile {
    let names = [
        ("_text", 0),
        ("init_top_pgt", 0x1000),
        ("linux_banner", 0x8000),
        ("init_task", 0x9000),
        ("init_mm", 0xa000),
        ("prb", 0xb000),
        ("_etext", 0x2_0000),
    ];
    let symbols = names.map(|(name, at)| Symbol {
        address: TEXT + at,
        kind: 'D',
        name: name.into(),
    });
    let structs: BTreeMap<String, Layout> = [
        ("mm_struct", layout(64, &[("pgd", 16, 8, "*u64")])),
        ("task_struct", layout(64, &[("comm", 8, 16, "char[16]")])),
        (
            "printk_ringbuffer",
            layout(
                128,
                &[
                    ("desc_ring", 0, 64, "prb_desc_ring"),
                    ("text_data_ring", 64, 32, "prb_data_ring"),
                ],
            ),
        ),
        (
            "prb_desc_ring",
            layout(
                64,
                &[
                    ("count_bits", 0, 4, "u32"),
                    ("descs", 8, 8, "*prb_desc"),
                    ("infos", 16, 8, "*printk_info"),
                    ("head_id", 24, 8, "atomic64_t"),
                    ("tail_id", 32, 8, "atomic64_t"),
                ],
            ),
        ),
        (
            "prb_data_ring",
            layout(32, &[("size_bits", 0, 4, "u32"), ("data", 8, 8, "*char")]),
        ),
        (
            "prb_desc",
            layout(
                24,
                &[
                    ("state_var", 0, 8, "atomic64_t"),
                    ("text_blk_lpos", 8, 16, "prb_data_blk_lpos"),
                ],
            ),
        ),
        (
            "prb_data_blk_lpos",
            layout(16, &[("begin", 0, 8, "u64"), ("next", 8, 8, "u64")]),
        ),
        (
            "printk_info",
            layout(
                32,
                &[
                    ("seq", 0, 8, "u64"),
                    ("ts_nsec", 8, 8, "u64"),
                    ("text_len", 16, 2, "u16"),
                    ("facility", 18, 1, "u8"),
                    ("level", 19, 1, "u8"),
                ],
            ),
        ),
    ]
    .map(|(name, layout)| (name.to_owned(), layout))
    .into();
    Profile {
        format: 1,
        release: "6.18.66".into(),
        banner: BANNER.into(),
        image_sha256: "0".repeat(64),
        config: BTreeMap::new(),
        symbols: Symbols::new(symbols.to_vec()),
        types: TypeTable {
            structs,
            enums: BTreeMap::new(),
        },
    }
}

fn machine() -> Ram {
    let mut ram = Ram(vec![0; 16 << 20]);
    let virtual_of = |at: u64| TEXT + SLIDE + at;
    // Four levels down to one 2 MiB page over the kernel.
    let index = |shift: u32| (virtual_of(0) >> shift) & 0x1ff;
    ram.word(BASE + 0x1000 + 8 * index(39), (BASE + 0x2000) | 1);
    ram.word(BASE + 0x2000 + 8 * index(30), (BASE + 0x3000) | 1);
    ram.word(BASE + 0x3000 + 8 * index(21), BASE | 0x81);
    ram.put(BASE + 0x8000, BANNER.as_bytes());
    // A second copy of the banner at a place no kernel starts from is ignored.
    ram.put(0x8100, BANNER.as_bytes());
    ram.put(BASE + 0x9008, b"swapper/0");
    ram.word(BASE + 0xa010, virtual_of(0x1000));

    let (ring, descs, infos, data) = (0xc000, 0xd000, 0xe000, 0xf000);
    ram.word(BASE + 0xb000, virtual_of(ring));
    ram.word(BASE + ring, 2);
    ram.word(BASE + ring + 8, virtual_of(descs));
    ram.word(BASE + ring + 16, virtual_of(infos));
    ram.word(BASE + ring + 24, 8);
    ram.word(BASE + ring + 32, 5);
    ram.word(BASE + ring + 64, 6);
    ram.word(BASE + ring + 72, virtual_of(data));
    // id, state, begin, next, text length
    for (id, state, begin, next, length) in [
        (5u64, 2u64, 16, 32, 3),
        (6, 0, 32, 48, 7),
        (7, 1, 3, 3, 0),
        (8, 2, 56, 80, 5),
    ] {
        let slot = id % 4;
        ram.word(BASE + descs + slot * 24, state << 62 | id);
        ram.word(BASE + descs + slot * 24 + 8, begin);
        ram.word(BASE + descs + slot * 24 + 16, next);
        ram.word(BASE + infos + slot * 32, id);
        ram.word(BASE + infos + slot * 32 + 8, id * 1_000_000);
        ram.put(
            BASE + infos + slot * 32 + 16,
            &(length as u16).to_le_bytes(),
        );
    }
    ram.put(BASE + data + 24, b"one");
    ram.put(BASE + data + 40, b"not yet");
    // The wrapped record starts over at the front, after its id word.
    ram.put(BASE + data + 8, b"eight");
    ram
}

#[test]
fn the_kernel_is_found_where_it_was_put_and_its_log_reads_back() {
    let kernel = Kernel::locate(Arc::new(Memory::new(machine())), Arc::new(profile())).unwrap();
    assert_eq!(kernel.bases().text_physical, BASE);
    assert_eq!(kernel.bases().slide, SLIDE);
    assert_eq!(
        kernel.translate(TEXT + SLIDE + 0x12345).unwrap(),
        BASE + 0x12345
    );
    assert!(matches!(
        kernel.translate(0x1000),
        Err(KernelError::NotMapped { .. })
    ));

    let log = read_log(&kernel).unwrap();
    let seen: Vec<(u64, &str)> = log
        .records
        .iter()
        .map(|r| (r.seq, r.text.as_str()))
        .collect();
    assert_eq!(seen, [(5, "one"), (7, ""), (8, "eight")]);
    assert_eq!(log.skipped, 0);
}

#[test]
fn a_kernel_that_is_not_the_profile_s_is_refused() {
    let mut other = profile();
    other.banner = "Linux version 6.18.66 (another build)\n".into();
    let found = Kernel::locate(Arc::new(Memory::new(machine())), Arc::new(other));
    assert!(matches!(
        found,
        Err(KernelError::NotFound { probes: 1.., .. })
    ));

    let mut moved = machine();
    moved.word(BASE + 0xa010, TEXT + SLIDE + 0x2000);
    let found = Kernel::locate(Arc::new(Memory::new(moved)), Arc::new(profile()));
    assert!(matches!(found, Err(KernelError::Mismatch { .. })));
}
