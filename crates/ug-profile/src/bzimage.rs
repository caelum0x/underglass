//! The kernel inside a `bzImage`, by the x86 boot protocol
//! (Documentation/arch/x86/boot.rst).

use std::io::Read;

use flate2::read::GzDecoder;

use crate::error::ProfileError;

const MAGIC: &[u8] = b"HdrS";
const SECTOR: usize = 512;
/// No kernel unpacks to more.
const MOST: u64 = 512 << 20;

pub(crate) fn is_bzimage(data: &[u8]) -> bool {
    data.get(0x202..0x206) == Some(MAGIC)
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    let b = data.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// The `vmlinux` a `bzImage` carries. Gzip only: the compression virtax's
/// guest kernel is built with.
pub(crate) fn unpack(data: &[u8]) -> Result<Vec<u8>, ProfileError> {
    let broken = |what: &str| ProfileError::Image(what.to_owned());
    let sectors = match data.get(0x1f1) {
        Some(0) => 4,
        Some(n) => usize::from(*n),
        None => return Err(broken("no boot header")),
    };
    let protected = (sectors + 1) * SECTOR;
    let offset = u32_at(data, 0x248).ok_or_else(|| broken("no payload offset"))?;
    let length = u32_at(data, 0x24c).ok_or_else(|| broken("no payload length"))?;
    let payload = data
        .get(protected + offset..protected + offset + length)
        .ok_or_else(|| broken("the payload is outside the file"))?;
    if !payload.starts_with(&[0x1f, 0x8b]) {
        return Err(broken("the kernel inside is not gzip compressed"));
    }
    let mut kernel = Vec::new();
    GzDecoder::new(payload)
        .take(MOST)
        .read_to_end(&mut kernel)?;
    Ok(kernel)
}
