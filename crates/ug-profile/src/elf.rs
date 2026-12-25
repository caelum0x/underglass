//! The little of 64-bit little-endian ELF a kernel image asks for: a section
//! by name, and the bytes at a virtual address.

use crate::error::ProfileError;

const LOAD: u32 = 1;

pub(crate) fn is_elf(data: &[u8]) -> bool {
    data.starts_with(b"\x7fELF\x02\x01")
}

fn number(data: &[u8], at: u64, bytes: usize) -> Result<u64, ProfileError> {
    let at = usize::try_from(at).unwrap_or(usize::MAX);
    let part = data
        .get(at..at.saturating_add(bytes))
        .ok_or_else(|| ProfileError::Image(format!("the ELF file is cut off at {at:#x}")))?;
    Ok(part.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b)))
}

fn slice(data: &[u8], offset: u64, len: u64) -> Result<&[u8], ProfileError> {
    offset
        .checked_add(len)
        .and_then(|end| data.get(offset as usize..usize::try_from(end).ok()?))
        .ok_or_else(|| ProfileError::Image("an ELF part outside the file".into()))
}

pub(crate) fn section<'a>(data: &'a [u8], wanted: &str) -> Result<Option<&'a [u8]>, ProfileError> {
    let headers = number(data, 0x28, 8)?;
    let size = number(data, 0x3a, 2)?;
    let count = number(data, 0x3c, 2)?;
    let names_header = headers + number(data, 0x3e, 2)? * size;
    let names = number(data, names_header + 0x18, 8)?;
    for index in 0..count {
        let header = headers + index * size;
        let name = names + number(data, header, 4)?;
        let found = data
            .get(name as usize..)
            .and_then(|rest| rest.split(|b| *b == 0).next());
        if found == Some(wanted.as_bytes()) {
            let offset = number(data, header + 0x18, 8)?;
            let len = number(data, header + 0x20, 8)?;
            return slice(data, offset, len).map(Some);
        }
    }
    Ok(None)
}

/// The bytes the file loads at `address`, up to the end of their segment.
pub(crate) fn loaded(data: &[u8], address: u64) -> Result<Option<&[u8]>, ProfileError> {
    let headers = number(data, 0x20, 8)?;
    let size = number(data, 0x36, 2)?;
    let count = number(data, 0x38, 2)?;
    for index in 0..count {
        let header = headers + index * size;
        if number(data, header, 4)? != u64::from(LOAD) {
            continue;
        }
        let offset = number(data, header + 8, 8)?;
        let start = number(data, header + 16, 8)?;
        let len = number(data, header + 32, 8)?;
        if address >= start && address - start < len {
            let into = address - start;
            return slice(data, offset + into, len - into).map(Some);
        }
    }
    Ok(None)
}
