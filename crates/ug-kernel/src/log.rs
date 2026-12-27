//! The kernel's `printk` ring, read as the kernel's own readers read it
//! (`kernel/printk/printk_ringbuffer.c`): descriptors from the tail to the
//! head, a record taken only when its descriptor says it is complete, and says
//! the same after its text was copied.

use serde::Serialize;
use ug_profile::Layout;

use crate::error::KernelError;
use crate::kernel::Kernel;

/// The top two bits of a descriptor's word are its state, the rest its id.
const STATE_SHIFT: u32 = 62;
const ID_MASK: u64 = (1 << STATE_SHIFT) - 1;
const COMMITTED: u64 = 1;
const FINALIZED: u64 = 2;
/// Positions that name no data: a record of an empty line has this in both.
const EMPTY_LINE: u64 = 3;
/// `LOG_BUF_SHIFT` is at most 25, a descriptor stands for 32 bytes of text.
const MOST_COUNT_BITS: u32 = 20;
const MOST_SIZE_BITS: u32 = 25;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Record {
    pub seq: u64,
    pub time_ns: u64,
    /// 0 emergency to 7 debug.
    pub level: u8,
    /// 0 the kernel, 1 and up a program that wrote to `/dev/kmsg`.
    pub facility: u8,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Log {
    pub records: Vec<Record>,
    /// Records that were being written, or whose text was gone already.
    pub skipped: u64,
}

/// Numbers out of copied structures, by the profile's layout.
struct Shape<'a> {
    layout: &'a Layout,
    name: &'static str,
}

impl<'a> Shape<'a> {
    fn of(kernel: &'a Kernel, name: &'static str) -> Result<Self, KernelError> {
        let layout = kernel.profile().types.layout(name);
        let layout = layout.ok_or_else(|| KernelError::NoField(format!("structure {name}")))?;
        Ok(Self { layout, name })
    }

    fn size(&self) -> usize {
        self.layout.size as usize
    }

    fn number(&self, bytes: &[u8], field: &str) -> Result<u64, KernelError> {
        let missing = || KernelError::NoField(format!("{}.{field}", self.name));
        let found = self.layout.fields.get(field).ok_or_else(missing)?;
        let start = found.offset as usize;
        let part = bytes
            .get(start..start + (found.size as usize).min(8))
            .ok_or_else(missing)?;
        let value = part.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b));
        Ok(match found.bits {
            Some((first, width)) => {
                (value >> first) & (u64::MAX >> (64 - u32::from(width).min(64)))
            }
            None => value,
        })
    }

    fn offset(&self, field: &str) -> Result<usize, KernelError> {
        let found = self.layout.fields.get(field);
        let found = found.ok_or_else(|| KernelError::NoField(format!("{}.{field}", self.name)))?;
        Ok(found.offset as usize)
    }
}

/// Where the text of a data block lies in the text ring, its id word left out.
fn block(begin: u64, next: u64, size_bits: u32) -> Option<std::ops::Range<usize>> {
    let size = 1u64 << size_bits;
    let wraps = |position: u64| position >> size_bits;
    let index = |position: u64| position & (size - 1);
    let (start, length) = if wraps(begin) == wraps(next) && begin < next {
        (index(begin), next - begin)
    } else if wraps(begin.wrapping_add(size)) == wraps(next) {
        // Too long for the end of the ring: it starts over at the beginning.
        (0, index(next))
    } else {
        return None;
    };
    (length >= 8 && start + length <= size).then(|| (start + 8) as usize..(start + length) as usize)
}

pub fn read_log(kernel: &Kernel) -> Result<Log, KernelError> {
    let ring = kernel.u64(kernel.symbol("prb")?)?;
    let buffer = kernel.object("printk_ringbuffer", ring)?;
    let descriptors = buffer.member("desc_ring")?;
    let data = buffer.member("text_data_ring")?;
    let count_bits = descriptors.number("count_bits")? as u32;
    let size_bits = data.number("size_bits")? as u32;
    if count_bits > MOST_COUNT_BITS || size_bits > MOST_SIZE_BITS {
        return Err(KernelError::Corrupt {
            what: "the printk ring",
            address: ring,
            why: format!("{count_bits} bits of records, {size_bits} of text"),
        });
    }
    let count = 1u64 << count_bits;
    let desc = Shape::of(kernel, "prb_desc")?;
    let info = Shape::of(kernel, "printk_info")?;
    let positions = Shape::of(kernel, "prb_data_blk_lpos")?;
    let table = descriptors.number("descs")?;
    let tail = descriptors.number("tail_id")? & ID_MASK;
    let head = descriptors.number("head_id")? & ID_MASK;

    let before = kernel.bytes(table, count as usize * desc.size())?;
    let infos = kernel.bytes(descriptors.number("infos")?, count as usize * info.size())?;
    let text = kernel.bytes(data.number("data")?, 1 << size_bits)?;
    // The second look: what changed meanwhile is not believed.
    let after = kernel.bytes(table, count as usize * desc.size())?;

    let state_at = desc.offset("state_var")?;
    let lpos_at = desc.offset("text_blk_lpos")?;
    // Both are taken out of one descriptor below: a profile that puts them
    // past its end is refused here and not sliced out of bounds.
    if state_at + 8 > desc.size() || lpos_at + positions.size() > desc.size() {
        return Err(KernelError::Corrupt {
            what: "the printk ring",
            address: ring,
            why: format!("fields past a descriptor of {} bytes", desc.size()),
        });
    }
    let mut log = Log::default();
    let mut id = tail;
    for _ in 0..count {
        let index = (id & (count - 1)) as usize;
        let entry = &before[index * desc.size()..][..desc.size()];
        let again = &after[index * desc.size()..][..desc.size()];
        let state = desc.number(entry, "state_var")?;
        let ours = state & ID_MASK == id;
        let complete = matches!(state >> STATE_SHIFT, COMMITTED | FINALIZED);
        let steady = entry[state_at..][..8] == again[state_at..][..8];
        if ours && complete && steady {
            let meta = &infos[index * info.size()..][..info.size()];
            let lpos = &entry[lpos_at..][..positions.size()];
            let begin = positions.number(lpos, "begin")?;
            let next = positions.number(lpos, "next")?;
            let length = info.number(meta, "text_len")? as usize;
            let bytes = match (begin & 1, next & 1) {
                (0, 0) => block(begin, next, size_bits)
                    .and_then(|at| text.get(at))
                    .filter(|room| room.len() >= length)
                    .map(|room| &room[..length]),
                _ => (begin == EMPTY_LINE && next == EMPTY_LINE).then_some(&text[..0]),
            };
            match bytes {
                Some(bytes) => log.records.push(Record {
                    seq: info.number(meta, "seq")?,
                    time_ns: info.number(meta, "ts_nsec")?,
                    level: info.number(meta, "level")? as u8,
                    facility: info.number(meta, "facility")? as u8,
                    text: String::from_utf8_lossy(bytes).into_owned(),
                }),
                None => log.skipped += 1,
            }
        } else if ours && complete {
            log.skipped += 1;
        }
        if id == head {
            break;
        }
        id = (id + 1) & ID_MASK;
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::block;

    #[test]
    fn a_block_at_the_end_of_the_ring_starts_over() {
        // A ring of 64 bytes, in its first wrap and across into the second.
        assert_eq!(block(0, 24, 6), Some(8..24));
        assert_eq!(block(64 + 8, 64 + 32, 6), Some(16..32));
        assert_eq!(block(56, 64 + 16, 6), Some(8..16));
        // Two wraps apart is not a block.
        assert_eq!(block(0, 130, 6), None);
    }
}
