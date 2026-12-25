//! `underglass bpf`: the BPF programs loaded in a machine.

use std::process::ExitCode;

use clap::Parser;
use ug_objects::bpf;
use ug_objects::cli::{self, Common, Result};

/// The BPF programs of a machine, read from outside.
#[derive(Parser)]
#[command(name = "underglass bpf")]
struct Arguments {
    #[command(flatten)]
    common: Common,
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let programs = bpf::programs(&kernel)?;
    if arguments.common.json {
        cli::json(&programs)?;
        return Ok(0);
    }
    if programs.is_empty() {
        cli::line("no BPF program is loaded")?;
        return Ok(0);
    }
    let rows: Vec<Vec<String>> = programs
        .iter()
        .map(|p| {
            vec![
                p.id.to_string(),
                p.kind.clone(),
                p.name.clone(),
                p.tag.clone(),
                p.uid.map_or("-".into(), |u| u.to_string()),
                p.compiled_bytes.to_string(),
                p.attached_to.clone().unwrap_or_else(|| p.links.join(", ")),
            ]
        })
        .collect();
    cli::table(
        &["ID", "KIND", "NAME", "TAG", "UID", "BYTES", "ATTACHED"],
        &rows,
    )?;
    Ok(0)
}

fn main() -> ExitCode {
    cli::main("bpf", || run(Arguments::parse()))
}
