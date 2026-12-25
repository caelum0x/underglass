//! What the commands of this crate share: the arguments `underglass` passes
//! on, opening a target, and printing what a guest wrote without letting it
//! write to the terminal.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Args;
use serde::Serialize;
use ug_kernel::Kernel;
use ug_session::{Session, Target};

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Args)]
pub struct Common {
    /// A machine or a memory dump.
    pub target: String,
    /// A kernel profile to use before the built-in ones.
    #[arg(long, env = "UNDERGLASS_PROFILE")]
    pub profile: Vec<PathBuf>,
    /// Print JSON.
    #[arg(long)]
    pub json: bool,
}

impl Common {
    /// The target's kernel, and whether the machine is running.
    pub fn open(&self) -> Result<(Kernel, bool)> {
        let target = Target::parse(&self.target);
        let live = matches!(target, Target::Machine(_));
        Ok((Session::new(&self.profile)?.kernel(&target)?, live))
    }
}

/// The command could not do its work. The numbers are `underglass`'s own:
/// 0 nothing found, 1 a finding, 2 a wrong command line, 3 this.
const FAILED: u8 = 3;

/// Runs a command; its number is the program's exit status.
pub fn main(name: &str, run: impl FnOnce() -> Result<u8>) -> ExitCode {
    match run() {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("underglass {name}: {}", printable(&error.to_string()));
            ExitCode::from(FAILED)
        }
    }
}

/// `text` with every control character made visible.
pub fn printable(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            c if c.is_control() => shown.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => shown.push(c),
        }
    }
    shown
}

/// A line to standard output; a reader that went away ends the program quietly.
pub fn line(text: &str) -> Result {
    match writeln!(io::stdout().lock(), "{}", printable(text)) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        other => Ok(other?),
    }
}

/// A blank line and the title of what follows.
pub fn heading(title: &str) -> Result {
    line("")?;
    line(title)
}

pub fn json(value: &impl Serialize) -> Result {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

/// Columns as wide as their widest entry.
pub fn table(header: &[&str], rows: &[Vec<String>]) -> Result {
    let clean: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|cell| printable(cell)).collect())
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|column| {
            let cells = clean.iter().filter_map(|row| row.get(column));
            cells
                .map(|c| c.chars().count())
                .chain([header[column].len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let row = |cells: &[String]| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        line(padded.join("  ").trim_end())
    };
    row(&header.iter().map(|h| (*h).to_owned()).collect::<Vec<_>>())?;
    clean.iter().try_for_each(|cells| row(cells))
}
