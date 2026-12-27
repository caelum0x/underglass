//! What is damaged, made from a seed and a case number so that any case can be
//! run again alone.

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::Value;
use ug_mem::{DumpSource, GuestPhys, Memory, PAGE, PageSource};
use ug_profile::Profile;

use crate::readers;
use crate::source::{Damaged, Page, Seen};

const BYTES: usize = PAGE as usize;

pub struct Case {
    pub kind: &'static str,
    /// The changed pages and the size; `None` where the case never gets as far.
    pub memory: Option<(HashMap<u64, Page>, u64)>,
    pub profile: Option<Arc<Profile>>,
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

pub struct Maker {
    pub base: Arc<DumpSource>,
    profile: Arc<Profile>,
    packed: Vec<u8>,
    groups: Vec<Vec<u64>>,
    seed: u64,
}

impl Maker {
    pub fn new(
        base: Arc<DumpSource>,
        profile: &Path,
        seed: u64,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let packed = std::fs::read(profile)?;
        let profile = Arc::new(Profile::load(packed.as_slice())?);
        let seen: Seen = Arc::new(Mutex::new(BTreeSet::new()));
        let clean = Damaged {
            base: base.clone(),
            size: base.size(),
            changed: HashMap::new(),
            seen: Some(seen.clone()),
        };
        // The pages of each reader apart, so that the few a small walk needs are
        // damaged as often as the many of the log.
        let memory = Arc::new(Memory::new(clean));
        let mut groups: Vec<Vec<u64>> = Vec::new();
        let ran = readers::all(memory.clone(), profile.clone(), &mut || {
            let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
            if !seen.is_empty() {
                groups.push(std::mem::take(&mut *seen).into_iter().collect());
            }
            // The next reader reads from the file again, not from the cache.
            let _ = GuestPhys::refresh(memory.as_ref());
        });
        if let Some(r) = ran.iter().find(|r| !r.answered) {
            return Err(format!("{} does not answer on the clean copy", r.name).into());
        }
        Ok(Self {
            base,
            profile,
            packed,
            groups,
            seed,
        })
    }

    pub fn touched(&self) -> usize {
        self.groups.iter().flatten().collect::<BTreeSet<_>>().len()
    }

    /// A page one reader needs.
    fn pick(&self, r: &mut Random) -> u64 {
        let group = &self.groups[r.below(self.groups.len() as u64) as usize];
        group[r.below(group.len() as u64) as usize]
    }

    fn page(&self, changed: &mut HashMap<u64, Page>, at: u64) -> Page {
        if let Some(page) = changed.remove(&at) {
            return page;
        }
        let mut page: Page = Box::new([0; BYTES]);
        // A page past the end stays zeros: it is never asked for.
        let _ = self.base.fetch(at, &mut page[..]);
        page
    }

    /// Changes `how_many` pages the readers look at.
    fn change(
        &self,
        r: &mut Random,
        how_many: u64,
        mut edit: impl FnMut(&mut Random, &mut [u8; BYTES], u64),
    ) -> HashMap<u64, Page> {
        let mut changed = HashMap::new();
        for _ in 0..how_many {
            let at = self.pick(r);
            let mut page = self.page(&mut changed, at);
            edit(r, &mut page, at);
            changed.insert(at, page);
        }
        changed
    }

    pub fn case(&self, number: u64) -> Case {
        let mut r = Random(self.seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ number);
        let size = self.base.size();
        let memory = |kind, changed, size| Case {
            kind,
            memory: Some((changed, size)),
            profile: Some(self.profile.clone()),
        };
        // Few pages leave the kernel findable; many test the early refusals.
        let spread = 1 << r.below(9);
        match number % 8 {
            0 => {
                let flips = 1 << r.below(12);
                let changed = self.change(&mut r, spread, |r, page, _| {
                    for _ in 0..flips {
                        page[r.below(PAGE) as usize] ^= 1 << r.below(8);
                    }
                });
                memory("bits flipped", changed, size)
            }
            1 => {
                let changed = self.change(&mut r, spread, |r, page, _| {
                    let how = r.below(3);
                    for byte in page.iter_mut() {
                        *byte = match how {
                            0 => 0,
                            1 => 0xff,
                            _ => r.next() as u8,
                        };
                    }
                });
                memory("pages wiped", changed, size)
            }
            2 => {
                // Huge lengths and counts, as 4 and as 8 bytes.
                const VALUES: [u64; 8] = [
                    u64::MAX,
                    u64::MAX >> 1,
                    u32::MAX as u64,
                    i32::MAX as u64,
                    1 << 32,
                    1 << 26,
                    1 << 20,
                    0xffff,
                ];
                let words = 1 << r.below(8);
                let changed = self.change(&mut r, spread, |r, page, _| {
                    for _ in 0..words {
                        let value = VALUES[r.below(8) as usize].to_le_bytes();
                        let width = if r.below(2) == 0 { 4 } else { 8 };
                        let at = r.below(PAGE / width as u64) as usize * width;
                        page[at..at + width].copy_from_slice(&value[..width]);
                    }
                });
                memory("huge lengths", changed, size)
            }
            3 => {
                // Pointers led elsewhere: to another of the page, to themselves' neighbour.
                let words = 1 << r.below(8);
                let changed = self.change(&mut r, spread, |r, page, _| {
                    let pointers: Vec<usize> = (0..BYTES / 8)
                        .filter(|i| page[i * 8 + 6] == 0xff && page[i * 8 + 7] == 0xff)
                        .collect();
                    if pointers.is_empty() {
                        return;
                    }
                    for _ in 0..words {
                        let from = pointers[r.below(pointers.len() as u64) as usize] * 8;
                        let to = pointers[r.below(pointers.len() as u64) as usize] * 8;
                        let mut word = [0; 8];
                        word.copy_from_slice(&page[from..from + 8]);
                        page[to..to + 8].copy_from_slice(&word);
                    }
                });
                memory("pointers crossed", changed, size)
            }
            4 => {
                // One pointer written over a whole page: trees and lists that go round.
                let pages = 1 + r.below(4);
                let changed = self.change(&mut r, pages, |r, page, _| {
                    let found = (0..BYTES / 8)
                        .map(|i| (i + r.0 as usize % 512) % 512)
                        .find(|i| page[i * 8 + 6] == 0xff && page[i * 8 + 7] == 0xff);
                    let Some(found) = found else { return };
                    let mut word = [0; 8];
                    word.copy_from_slice(&page[found * 8..found * 8 + 8]);
                    let low = [0, 1, 2, 3][r.below(4) as usize];
                    word[0] = word[0] & !3 | low;
                    let from = r.below(512) as usize;
                    let to = (from + 1 + r.below(512) as usize).min(512);
                    for slot in from..to {
                        page[slot * 8..slot * 8 + 8].copy_from_slice(&word);
                    }
                });
                memory("pointers going round", changed, size)
            }
            5 => {
                let end = match r.below(3) {
                    0 => r.below(size),
                    1 => self.pick(&mut r),
                    _ => r.below(64 << 20),
                };
                memory("cut short", HashMap::new(), end / PAGE * PAGE)
            }
            6 => Case {
                kind: "profile file damaged",
                memory: Some((HashMap::new(), size)),
                profile: self.damaged_file(&mut r),
            },
            _ => Case {
                kind: "profile with huge numbers",
                memory: Some((HashMap::new(), size)),
                profile: self.damaged_fields(&mut r),
            },
        }
    }

    /// The packed file cut or flipped, or its header replaced.
    fn damaged_file(&self, r: &mut Random) -> Option<Arc<Profile>> {
        let mut bytes = self.packed.clone();
        match r.below(4) {
            0 => bytes.truncate(r.below(bytes.len() as u64) as usize),
            1 => {
                let at = r.below(bytes.len() as u64) as usize;
                bytes[at] ^= 1 << r.below(8);
            }
            2 => bytes[..10].iter_mut().for_each(|b| *b = r.next() as u8),
            // Zeros that unpack to far more than any profile: 2 GB.
            _ if r.below(20) == 0 => bytes = bomb(),
            _ => {
                let at = r.below(bytes.len() as u64 - 64) as usize;
                bytes[at..at + 64]
                    .iter_mut()
                    .for_each(|b| *b = r.next() as u8);
            }
        }
        Profile::load(bytes.as_slice()).ok().map(Arc::new)
    }

    /// A profile that parses, with offsets, sizes and bit fields that lie.
    fn damaged_fields(&self, r: &mut Random) -> Option<Arc<Profile>> {
        let mut text = Vec::new();
        GzDecoder::new(self.packed.as_slice())
            .read_to_end(&mut text)
            .ok()?;
        let mut value: Value = serde_json::from_slice(&text).ok()?;
        let structs = value
            .get_mut("types")?
            .get_mut("structs")?
            .as_object_mut()?;
        let names: Vec<String> = structs.keys().cloned().collect();
        const VALUES: [u64; 6] = [u32::MAX as u64, 1 << 31, 1 << 24, 4096, 255, 0];
        for _ in 0..1 + r.below(64) {
            let name = &names[r.below(names.len() as u64) as usize];
            let layout = structs.get_mut(name)?;
            let number = VALUES[r.below(6) as usize];
            if r.below(8) == 0 {
                layout["s"] = number.into();
                continue;
            }
            let Some(fields) = layout.get_mut("f").and_then(Value::as_object_mut) else {
                continue;
            };
            let at = r.below(fields.len() as u64) as usize;
            let Some(field) = fields.values_mut().nth(at) else {
                continue;
            };
            match r.below(4) {
                0 => field["o"] = number.into(),
                1 => field["s"] = number.into(),
                2 => field["b"] = serde_json::json!([r.below(256), r.below(256)]),
                _ => field["t"] = format!("u64[{number}]").into(),
            }
        }
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        serde_json::to_writer(&mut packed, &value).ok()?;
        Profile::load(packed.finish().ok()?.as_slice())
            .ok()
            .map(Arc::new)
    }
}

/// A small file that unpacks to 2 GB.
fn bomb() -> Vec<u8> {
    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    let zeros = vec![b' '; 1 << 20];
    for _ in 0..2048 {
        if packed.write_all(&zeros).is_err() {
            break;
        }
    }
    packed.finish().unwrap_or_default()
}
