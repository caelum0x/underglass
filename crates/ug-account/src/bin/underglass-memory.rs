//! `underglass memory <machine>`: whose every page is. With `--written` (the
//! default for a running fork), only the pages the machine holds of its own.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use ug_account::report::{Report, size};
use ug_account::{Census, cli};
use ug_mem::{PAGE, RunSet};
use ug_objects::cli::{Common, Result, json, line, main as run_command};

/// Whose every page of a machine's memory is: programs, files, kernel objects.
#[derive(Parser)]
#[command(name = "underglass memory")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// Count only the pages the machine has written since it started: what a
    /// fork costs its host beyond the point it came from.
    #[arg(long)]
    written: bool,
    /// Count every page of memory, also of a running machine.
    #[arg(long, conflicts_with = "written")]
    all: bool,
    /// Owners named for each kind.
    #[arg(long, default_value_t = 8)]
    top: usize,
    /// Write every frame's owner to this file, one line a run of frames.
    #[arg(long)]
    map: Option<PathBuf>,
}

fn run(arguments: &Arguments) -> Result<u8> {
    let common = &arguments.common;
    let (kernel, live) = common.open()?;
    let census = Census::take(&kernel)?;
    // A running machine's question is what it costs; a dump has no layers.
    let written = arguments.written || (live && !arguments.all);
    let frames: Vec<usize> = match written {
        true => {
            let held = RunSet::new(kernel.memory().written()?);
            census.frames_of(held.runs())
        }
        false => (0..census.frames_total()).collect(),
    };
    let report = Report::of(&census, frames.iter().copied(), arguments.top);
    if let Some(path) = &arguments.map {
        write_map(&census, path)?;
    }
    if common.json {
        json(&report)?;
        return Ok(0);
    }
    if written && !live {
        line("A dump has no layers of its own: every page of it counts.")?;
    }
    line(&match written && live {
        true => format!(
            "This machine holds {} of its own: what it wrote since it started.",
            size(frames.len() as u64 * PAGE)
        ),
        false => format!(
            "{} of memory, every page accounted for.",
            size(report.bytes)
        ),
    })?;
    for said in report.advice() {
        line(&said)?;
    }
    cli::print_report(&report)?;
    Ok(0)
}

/// `first-frame count owner`, for tools that draw the memory.
fn write_map(census: &Census, path: &std::path::Path) -> Result {
    use std::io::Write;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut frame = 0;
    while frame < census.frames_total() {
        let id = census.owner_id(frame);
        let mut after = frame + 1;
        while after < census.frames_total() && census.owner_id(after) == id {
            after += 1;
        }
        if let Some(owner) = census.owner(frame) {
            writeln!(
                file,
                "{frame} {} {:?} {}",
                after - frame,
                owner.category,
                ug_objects::cli::printable(&owner.shown())
            )?;
        }
        frame = after;
    }
    Ok(file.flush()?)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    run_command("memory", || run(&arguments))
}
