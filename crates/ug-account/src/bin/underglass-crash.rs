//! `underglass crash <machine>`: why its kernel died.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use ug_account::address::Reader;
use ug_account::{cli, crash};
use ug_objects::cli::{Common, Result, heading, json, line, main as run_command};

/// Why a machine's kernel died: what it said, the process it served, the
/// instruction and its registers, and who held the memory. Exits 1 when the
/// kernel did die or fault.
#[derive(Parser)]
#[command(name = "underglass crash")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// Read the fault's text from this file (a saved console or `dmesg`) and
    /// explain it against this machine's memory.
    #[arg(long)]
    report: Option<PathBuf>,
}

fn run(arguments: &Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let reader = Reader::new(&kernel)?;
    let report = arguments
        .report
        .as_ref()
        .map(std::fs::read_to_string)
        .transpose()?;
    let found = crash::explain(&reader, report.as_deref())?;
    let dead = found.oops.panic.is_some() || found.oops.fault.is_some();
    if arguments.common.json {
        json(&found)?;
        return Ok(u8::from(dead));
    }
    for said in &found.answer {
        line(said)?;
    }
    if !dead {
        return Ok(0);
    }
    if !found.instructions.is_empty() {
        heading("the instructions up to the one it stopped at")?;
        for instruction in &found.instructions {
            let mark = if instruction.faulted { "->" } else { "  " };
            line(&format!(
                "  {mark} {:#x}  {}",
                instruction.address, instruction.text
            ))?;
        }
    }
    if !found.registers.is_empty() {
        heading("what the registers pointed to")?;
        for named in &found.registers {
            line(&format!(
                "    {:<4} {:#x}  {}",
                named.register, named.value, named.what
            ))?;
        }
    }
    if !found.oops.trace.is_empty() {
        heading("the way there")?;
        for frame in &found.oops.trace {
            line(&format!("    {frame}"))?;
        }
    }
    heading("memory when it died")?;
    cli::print_report(&found.memory)?;
    if !found.last_lines.is_empty() {
        heading("the last the kernel said before")?;
        for said in &found.last_lines {
            line(&format!("    {said}"))?;
        }
    }
    Ok(1)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    run_command("crash", || run(&arguments))
}
