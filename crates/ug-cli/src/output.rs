//! Printing. Everything a machine says is the guest's to choose, so no control
//! character of it reaches the terminal of the person reading.

use std::io::{self, Write};

use serde::Serialize;

use super::cmd::Exit;

/// The bytes a colour sequence (`ESC [ … m`) takes at the start of `text`.
fn colour(text: &str) -> Option<usize> {
    let body = text.strip_prefix("\x1b[")?;
    let end = body.find(|c: char| !c.is_ascii_digit() && c != ';')?;
    (body.as_bytes()[end] == b'm').then_some(2 + end + 1)
}

/// `text` with colours taken out and every other control character, but the
/// line end and the tab, made visible.
pub fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(length) = colour(rest) {
            rest = &rest[length..];
            continue;
        }
        match c {
            '\n' | '\t' => out.push(c),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

pub fn json(value: &impl Serialize) -> super::cmd::Result {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(Exit::Clean)
}

/// A line to standard output; a reader that went away ends the program quietly.
pub fn line(text: &str) -> super::cmd::Result {
    match writeln!(io::stdout().lock(), "{text}") {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        other => {
            other?;
            Ok(Exit::Clean)
        }
    }
}

pub fn bytes(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..0x10_0000 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        0x10_0000..0x4000_0000 => format!("{:.1} MiB", bytes as f64 / f64::from(1 << 20)),
        _ => format!("{:.1} GiB", bytes as f64 / f64::from(1 << 30)),
    }
}

/// `text` for one cell of a table: no line end and no tab of a guest's.
pub fn cell(text: &str) -> String {
    printable(text).replace(['\n', '\t'], " ")
}

/// The header and the rows, columns as wide as their widest entry.
pub fn columns(header: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let width = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells
            .map(|c| c.chars().count())
            .chain([header[column].len()])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..header.len()).map(width).collect();
    let row = |cells: &[String]| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        padded.join("  ").trim_end().to_owned()
    };
    let head: Vec<String> = header.iter().map(|h| (*h).to_owned()).collect();
    std::iter::once(row(&head))
        .chain(rows.iter().map(|cells| row(cells)))
        .collect()
}

pub fn table(header: &[&str], rows: &[Vec<String>]) -> super::cmd::Result {
    for row in columns(header, rows) {
        line(&row)?;
    }
    Ok(Exit::Clean)
}

#[cfg(test)]
mod tests {
    use super::printable;

    #[test]
    fn a_guest_cannot_write_to_the_reader_s_terminal() {
        assert_eq!(printable("a\x1b[2J\x07\tb\n"), "a\\x1b[2J\\x07\tb\n");
        assert_eq!(printable("\u{9b}31m"), "\\x9b31m");
        assert_eq!(printable("\x1b[2m\x1b[32;1m INFO\x1b[0m"), " INFO");
        assert_eq!(printable("\x1b]0;title\x07"), "\\x1b]0;title\\x07");
    }
}
