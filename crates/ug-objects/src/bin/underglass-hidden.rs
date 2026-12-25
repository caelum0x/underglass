//! `underglass hidden`: processes and modules that took themselves out of the
//! machine's lists, and code nobody owns. Exit status 2 where there is one.

use std::process::ExitCode;

use clap::Parser;
use ug_objects::cli::{self, Common, Result};

/// What hides in a machine, read from outside.
#[derive(Parser)]
#[command(name = "underglass hidden")]
struct Arguments {
    #[command(flatten)]
    common: Common,
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let mut findings = Vec::new();
    for check in ug_objects::checks() {
        let found = ug_kernel::confirmed(&kernel, check.as_ref())
            .map_err(|error| format!("{}: {error}", check.name()))?;
        findings.extend(found);
    }
    if arguments.common.json {
        cli::json(&findings)?;
    } else if findings.is_empty() {
        cli::line(
            "nothing hidden: every task is listed, every module too, and all code has an owner",
        )?;
    } else {
        for finding in &findings {
            cli::line(&finding.detail)?;
        }
    }
    Ok(if findings.is_empty() { 0 } else { 2 })
}

fn main() -> ExitCode {
    cli::main("hidden", || run(Arguments::parse()))
}
