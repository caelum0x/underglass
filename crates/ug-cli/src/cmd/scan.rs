//! `underglass scan`: look now. Through the daemon where one answers, so that
//! what is found is also told and kept; by itself for a dump or with `--direct`.

use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use ug_daemon::book::Book;
use ug_daemon::client::{Client, ClientError};
use ug_daemon::config::SourceKind;
use ug_daemon::proto::{Detail, Op, Reply};
use ug_daemon::report::ScanReport;
use ug_daemon::{now_ms, scan};
use ug_session::{Session, Target};

use super::{Context, Exit, Result, show, unexpected};
use crate::{checks, output};

#[derive(Args)]
pub struct Arguments {
    /// Machines or memory dumps; every machine of the worker when none is named.
    targets: Vec<String>,
    /// Read the machines from this process, not through the daemon (needs root).
    #[arg(long)]
    direct: bool,
    /// Seconds to wait for the daemon's scan.
    #[arg(long, default_value_t = 60)]
    wait: u64,
}

#[derive(Serialize)]
struct Looked {
    target: String,
    #[serde(flatten)]
    report: ScanReport,
    complete: bool,
}

fn no_checks() {
    if checks::all().is_empty() {
        eprintln!("underglass: no detection check is part of this program: nothing was checked");
    }
}

fn direct(context: &Context<'_>, targets: &[String]) -> Result {
    let session = Session::new(context.profiles)?;
    let checks = checks::all();
    let look = |target: String, memory| {
        let report = scan::scan(&session, memory, &checks, now_ms());
        Looked {
            complete: report.complete(),
            target,
            report,
        }
    };
    let mut looked = Vec::new();
    let mut machines = Vec::new();
    for target in targets {
        match Target::parse(target) {
            Target::Dump(path) => {
                let memory = session.open(&Target::Dump(path))?;
                looked.push(look(target.clone(), memory));
            }
            Target::Machine(name) => machines.push(name),
        }
    }
    if !machines.is_empty() || targets.is_empty() {
        let config = context.settings()?;
        let source = super::daemon::source(&config)?;
        let listed = source.list()?;
        let mut book = Book::default();
        book.observe(&listed, now_ms(), source.dated_layers(), 0);
        if targets.is_empty() {
            machines = listed.iter().map(|s| s.key.clone()).collect();
        }
        for wanted in machines {
            let key = match book.resolve(&wanted) {
                Ok(key) => key,
                // A hostname is known only once the machines have been read.
                Err(unknown) => {
                    for one in &listed {
                        let report = scan::scan(&session, source.open(&one.key)?, &[], now_ms());
                        book.record(&one.key, report, one, &[], 1);
                    }
                    book.resolve(&wanted).map_err(|_| unknown)?
                }
            };
            looked.push(look(wanted, source.open(&key)?));
        }
    }
    no_checks();
    let findings = looked.iter().map(|l| l.report.findings.len()).sum();
    let complete = looked.iter().all(|l| l.complete);
    if context.json {
        output::json(&looked)?;
    } else {
        if looked.is_empty() {
            output::line("no machine runs on this worker")?;
        }
        for one in &looked {
            show::report(&one.target, &one.report)?;
        }
    }
    Ok(Exit::of(findings, complete))
}

fn through(mut daemon: Client, context: &Context<'_>, arguments: &Arguments) -> Result {
    let wait_ms = arguments.wait.saturating_mul(1000);
    let mut details: Vec<Detail> = Vec::new();
    let wanted: Vec<Option<String>> = if arguments.targets.is_empty() {
        vec![None]
    } else {
        arguments.targets.iter().cloned().map(Some).collect()
    };
    for machine in wanted {
        match daemon.call(Op::Scan { machine, wait_ms })? {
            Reply::Scanned(scanned) => details.extend(scanned),
            _ => return Err(unexpected()),
        }
    }
    no_checks();
    let findings = details.iter().map(|d| d.open.len()).sum();
    let complete = details
        .iter()
        .all(|d| d.row.last.as_ref().is_some_and(|l| l.complete));
    if context.json {
        output::json(&details)?;
    } else {
        if details.is_empty() {
            output::line("no machine runs on this worker")?;
        }
        for detail in &details {
            show::detail(detail)?;
        }
    }
    Ok(Exit::of(findings, complete))
}

pub fn run(context: &Context<'_>, arguments: &Arguments) -> Result {
    let dumps = arguments.targets.iter().any(|t| PathBuf::from(t).is_file());
    if arguments.direct || dumps {
        return direct(context, &arguments.targets);
    }
    let config = context.settings()?;
    match Client::connect(&config.daemon.socket) {
        Ok(daemon) => through(daemon, context, arguments),
        // No daemon: this process looks itself, if it can.
        Err(ClientError::Connect { .. })
            if context.socket.is_none() && config.source.kind == SourceKind::Virtax =>
        {
            direct(context, &arguments.targets)
        }
        Err(error) => Err(error.into()),
    }
}
