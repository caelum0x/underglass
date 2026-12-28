//! `underglass odd <machines>`: which machine of a fleet is not like the others.

use std::process::ExitCode;

use clap::Parser;
use ug_account::report::size;
use ug_account::{cli, fleet};
use ug_objects::cli::{Result, heading, json, line, main as run_command, table};

/// Which machine of a fleet is not like the others, and in what. Exits 1 when
/// one differs.
#[derive(Parser)]
#[command(name = "underglass odd")]
struct Arguments {
    /// Three or more machines or memory dumps.
    #[arg(required_unless_present = "all")]
    machines: Vec<String>,
    /// Every machine on this worker.
    #[arg(long, conflicts_with = "machines")]
    all: bool,
    /// A kernel profile to use before the built-in ones.
    #[arg(long, env = "UNDERGLASS_PROFILE")]
    profile: Vec<std::path::PathBuf>,
    /// Print JSON.
    #[arg(long)]
    json: bool,
}

#[cfg(target_os = "linux")]
fn every() -> Result<Vec<String>> {
    let control = ug_abi::Control::open()?;
    Ok(ug_mem::virtax::regions(&control)?
        .into_iter()
        .map(|region| region.memory)
        .collect())
}

#[cfg(not(target_os = "linux"))]
fn every() -> Result<Vec<String>> {
    Err("--all asks the virtax host module, which is on a worker".into())
}

fn run(arguments: &Arguments) -> Result<u8> {
    let session = cli::session(&arguments.profile)?;
    let names = match arguments.all {
        true => every()?,
        false => arguments.machines.clone(),
    };
    let mut machines = Vec::new();
    for name in names {
        match cli::open(&session, &name) {
            Ok((kernel, live)) => {
                let short = std::path::Path::new(&name)
                    .file_stem()
                    .map_or(name.clone(), |s| s.to_string_lossy().into_owned());
                machines.push((short, kernel, live));
            }
            // One machine that cannot be read does not hide the others.
            Err(error) => eprintln!("underglass odd: {name} is left out: {error}"),
        }
    }
    if machines.len() < 3 {
        return Err("it takes three machines to say which one differs".into());
    }
    let fleet = fleet::compare(&machines)?;
    let differs = fleet.members.iter().any(|m| m.score > 0.0);
    if arguments.json {
        json(&fleet)?;
        return Ok(u8::from(differs));
    }
    for said in &fleet.answer {
        line(said)?;
    }
    heading(&format!(
        "{} machines, {} things every one of them has",
        fleet.members.len(),
        fleet.shared
    ))?;
    let rows: Vec<Vec<String>> = fleet
        .members
        .iter()
        .map(|m| {
            let held = |kind| size(m.held.get(&kind).copied().unwrap_or(0));
            vec![
                m.name.clone(),
                format!("{:.1}", m.score),
                m.only.len().to_string(),
                m.lacks.len().to_string(),
                held(ug_account::Category::Process),
                held(ug_account::Category::FileCache),
                size(m.own_bytes),
            ]
        })
        .collect();
    table(
        &[
            "machine",
            "score",
            "only here",
            "lacking",
            "programs",
            "cached files",
            "pages of its own",
        ],
        &rows,
    )?;
    Ok(u8::from(differs))
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    run_command("odd", || run(&arguments))
}
