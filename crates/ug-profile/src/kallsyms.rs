//! The kernel's own symbol table, found in the bytes of a stripped image.
//!
//! `scripts/kallsyms.c` emits, each aligned to 8 bytes: the number of symbols,
//! the compressed names, a marker every 256 names, a table of 256 tokens, the
//! index of the tokens, the addresses relative to a base, and the base. The
//! token index is the part that can be recognised by its shape; the rest is
//! found from it and checked against itself.

use crate::error::ProfileError;
use crate::symbols::Symbol;

const TOKENS: usize = 256;
/// The longest a name may be in the compressed stream, in the kernel's own limit.
const LONGEST_NAME: usize = 512;

struct Tables<'a> {
    names: &'a [u8],
    tokens: [&'a [u8]; TOKENS],
    offsets: usize,
    count: usize,
}

fn u32_at(image: &[u8], at: usize) -> Option<u32> {
    let b = image.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u16_at(image: &[u8], at: usize) -> Option<u16> {
    let b = image.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

/// The index of the tokens: 256 numbers that start at 0 and only grow.
fn token_index(image: &[u8], at: usize) -> Option<[u16; TOKENS]> {
    if u16_at(image, at)? != 0 {
        return None;
    }
    let mut index = [0; TOKENS];
    for i in 1..TOKENS {
        index[i] = u16_at(image, at + 2 * i)?;
        let step = index[i].checked_sub(index[i - 1])?;
        if !(2..=LONGEST_NAME as u16).contains(&step) {
            return None;
        }
    }
    Some(index)
}

/// The token table that ends just before `end` and agrees with `index`.
fn token_table<'a>(
    image: &'a [u8],
    end: usize,
    index: &[u16; TOKENS],
) -> Option<(usize, [&'a [u8]; TOKENS])> {
    let last = usize::from(index[TOKENS - 1]);
    let latest = end.checked_sub(last + 2)?;
    let earliest = latest.saturating_sub(LONGEST_NAME + 8);
    'start: for start in (earliest..=latest).rev().filter(|s| s % 8 == 0) {
        let mut tokens = [&image[..0]; TOKENS];
        for (i, token) in tokens.iter_mut().enumerate() {
            let from = start + usize::from(index[i]);
            let rest = image.get(from..end)?;
            let len = rest.iter().position(|b| *b == 0);
            let Some(len) = len.filter(|len| *len > 0) else {
                continue 'start;
            };
            let ends_right = match index.get(i + 1) {
                Some(next) => from + len + 1 == start + usize::from(*next),
                None => end - (from + len + 1) < 8 && rest[len..].iter().all(|b| *b == 0),
            };
            if !ends_right {
                continue 'start;
            }
            *token = &rest[..len];
        }
        return Some((start, tokens));
    }
    None
}

/// The markers that end just before `end`, and where they start.
fn markers(image: &[u8], end: usize) -> Option<(usize, Vec<u32>)> {
    let mut at = end.checked_sub(4)?;
    // Padding to 8 bytes after an odd number of markers.
    if u32_at(image, at)? == 0 {
        at = at.checked_sub(4)?;
    }
    let mut found = vec![u32_at(image, at)?];
    while *found.last()? != 0 {
        at = at.checked_sub(4)?;
        let value = u32_at(image, at)?;
        if value >= *found.last()? {
            return None;
        }
        found.push(value);
    }
    found.reverse();
    (found.len() > 1).then_some((at, found))
}

/// One name of the compressed stream: its bytes and where the next one starts.
fn entry(names: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let mut len = usize::from(*names.get(at)?);
    let mut from = at + 1;
    if len & 0x80 != 0 {
        len = (len & 0x7f) | usize::from(*names.get(from)?) << 7;
        from += 1;
    }
    (len > 0 && len <= LONGEST_NAME)
        .then(|| Some((names.get(from..from + len)?, from + len)))
        .flatten()
}

/// Whether `count` names starting at `names` agree with every marker and end at it.
fn fits(names: &[u8], count: usize, markers: &[u32]) -> bool {
    let mut at = 0;
    for i in 0..count {
        if i % 256 == 0 && markers[i / 256] as usize != at {
            return false;
        }
        match entry(names, at) {
            Some((_, next)) => at = next,
            None => return false,
        }
    }
    names.len() - at < 8 && names[at..].iter().all(|b| *b == 0)
}

/// The number of symbols and the names before the markers at `end`.
fn names_before(image: &[u8], end: usize, markers: &[u32]) -> Option<(usize, usize)> {
    let blocks = markers.len();
    let last = markers[blocks - 1] as usize;
    let latest = end.checked_sub(last + 8)? / 8 * 8;
    let earliest = latest.saturating_sub(256 * (LONGEST_NAME + 2));
    (earliest..=latest).rev().step_by(8).find_map(|at| {
        let count = u32_at(image, at)? as usize;
        let possible = count > (blocks - 1) * 256 && count <= blocks * 256;
        (possible && fits(&image[at + 8..end], count, markers)).then_some((at + 8, count))
    })
}

fn tables_at(image: &[u8], at: usize) -> Option<Tables<'_>> {
    let index = token_index(image, at)?;
    let (table, tokens) = token_table(image, at, &index)?;
    let (markers_at, markers) = markers(image, table)?;
    let (names_at, count) = names_before(image, markers_at, &markers)?;
    Some(Tables {
        names: &image[names_at..markers_at],
        tokens,
        offsets: (at + 2 * TOKENS).next_multiple_of(8),
        count,
    })
}

fn read(image: &[u8], tables: &Tables<'_>) -> Option<Vec<Symbol>> {
    let base_at = (tables.offsets + 4 * tables.count).next_multiple_of(8);
    let base = u64::from(u32_at(image, base_at)?) | u64::from(u32_at(image, base_at + 4)?) << 32;
    let mut symbols = Vec::with_capacity(tables.count);
    let mut at = 0;
    for i in 0..tables.count {
        let (compressed, next) = entry(tables.names, at)?;
        at = next;
        let mut name = Vec::with_capacity(64);
        for token in compressed {
            name.extend_from_slice(tables.tokens[usize::from(*token)]);
        }
        let mut name = String::from_utf8(name).ok()?;
        if name.len() < 2 || !name.is_ascii() {
            return None;
        }
        symbols.push(Symbol {
            kind: name.remove(0),
            address: base.checked_add(u64::from(u32_at(image, tables.offsets + 4 * i)?))?,
            name,
        });
    }
    Some(symbols)
}

/// Every symbol of the kernel image (an uncompressed `vmlinux`).
pub fn decode(image: &[u8]) -> Result<Vec<Symbol>, ProfileError> {
    (0..image.len().saturating_sub(2 * TOKENS))
        .step_by(8)
        .find_map(|at| read(image, &tables_at(image, at)?))
        .ok_or(ProfileError::NoSymbols)
}
