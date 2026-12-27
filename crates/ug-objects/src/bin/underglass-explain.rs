//! `underglass explain <machine>`: why a machine that answers nothing waits.

use std::process::ExitCode;

use clap::Parser;
use ug_objects::cli::{self, Common, Result};
use ug_objects::wait::{self, Waiting};

/// What a silent machine is waiting for, read from outside.
#[derive(Parser)]
#[command(name = "underglass explain")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// Lines of the kernel log to show after the answer.
    #[arg(long, default_value_t = 5)]
    log: usize,
}

fn shown(w: &Waiting) -> Result {
    let seconds = w
        .seconds
        .map_or(String::new(), |s| format!(", not run for {s:.0} s"));
    cli::line("")?;
    cli::line(&format!(
        "{} (pid {}, state {}{seconds}) waits for {}",
        w.command, w.pid, w.state, w.waits_for
    ))?;
    w.stack
        .iter()
        .try_for_each(|frame| cli::line(&format!("    {frame}")))
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, live) = arguments.common.open()?;
    let explanation = wait::explain(&kernel, live)?;
    if arguments.common.json {
        cli::json(&explanation)?;
        return Ok(0);
    }
    for sentence in &explanation.answer {
        cli::line(sentence)?;
    }
    if let Some(init) = &explanation.init {
        shown(init)?;
    }
    for waiting in explanation.blocked.iter().filter(|w| w.pid != 1).take(6) {
        shown(waiting)?;
    }
    for disk in &explanation.disks {
        cli::heading(&format!(
            "disk {} ({}): {} unanswered",
            disk.name,
            disk.file_systems.join(", "),
            disk.unanswered.len()
        ))?;
        for r in disk.unanswered.iter().take(8) {
            let waited = r
                .waited_seconds
                .map_or("an unknown time".into(), |s| format!("{s:.1} s"));
            cli::line(&format!(
                "    {} of {} bytes at sector {}, waiting {waited}",
                r.operation, r.bytes, r.sector
            ))?;
        }
    }
    // The answer stands without the log, which a dying memory may not give.
    if arguments.log > 0
        && let Ok(log) = ug_kernel::read_log(&kernel)
    {
        cli::heading("the last lines of its kernel log")?;
        for record in &log.records[log.records.len().saturating_sub(arguments.log)..] {
            cli::line(&format!(
                "    [{:.3}] {}",
                record.time_ns as f64 / 1e9,
                record.text
            ))?;
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    cli::main("explain", || run(Arguments::parse()))
}
