//! `underglass diff <before> <after>`: what happened between two states.

use std::process::ExitCode;

use clap::Parser;
use ug_account::report::size;
use ug_account::{cli, diff};
use ug_objects::cli::{Result, heading, json, line, main as run_command, table};

/// What happened between two states of a machine: the pages that changed and
/// whose they are, the programs, connections, files and kernel messages.
#[derive(Parser)]
#[command(name = "underglass diff")]
struct Arguments {
    /// The earlier state: a memory dump.
    before: String,
    /// The later state: a dump, or the running machine itself.
    after: String,
    /// A kernel profile to use before the built-in ones.
    #[arg(long, env = "UNDERGLASS_PROFILE")]
    profile: Vec<std::path::PathBuf>,
    /// Print JSON.
    #[arg(long)]
    json: bool,
}

fn run(arguments: &Arguments) -> Result<u8> {
    let session = cli::session(&arguments.profile)?;
    let (before, _) = cli::open(&session, &arguments.before)?;
    let (after, _) = cli::open(&session, &arguments.after)?;
    let difference = diff::between(&before, &after)?;
    if arguments.json {
        json(&difference)?;
        return Ok(0);
    }
    for said in &difference.answer {
        line(said)?;
    }
    heading("changed pages, by what holds them now")?;
    cli::print_report(&difference.now)?;
    if difference.freed.bytes > 0 {
        heading("changed pages that are free now, by what held them before")?;
        cli::print_report(&difference.freed)?;
    }
    if !difference.files.is_empty() {
        heading("files in memory")?;
        let rows: Vec<Vec<String>> = difference
            .files
            .iter()
            .take(15)
            .map(|f| vec![size(f.before), size(f.after), f.path.clone()])
            .collect();
        table(&["before", "after", "file"], &rows)?;
    }
    let endpoints = difference
        .opened
        .iter()
        .map(|e| ("+", e))
        .chain(difference.closed.iter().map(|e| ("-", e)));
    let rows: Vec<Vec<String>> = endpoints
        .map(|(sign, e)| {
            vec![
                sign.to_owned(),
                format!("{} ({})", e.command, e.pid),
                e.shown(),
            ]
        })
        .collect();
    if !rows.is_empty() {
        heading("sockets")?;
        table(&["", "program", "what"], &rows)?;
    }
    if !difference.log.is_empty() {
        heading("the kernel said, in between")?;
        for said in difference.log.iter().rev().take(20).rev() {
            line(&format!("    [{:9.3}] {}", said.seconds, said.text))?;
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    run_command("diff", || run(&arguments))
}
