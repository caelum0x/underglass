//! `underglass top`: the fleet on one screen, forks under the machine they
//! came from. It asks the daemon; it reads no machine itself.

use std::io::{IsTerminal, Write};
use std::thread;
use std::time::Duration;

use clap::Args;
use ug_daemon::proto::{Fleet, Op, Reply, Row};

use super::{Context, Exit, Result, show, unexpected};
use crate::output::{self, bytes, cell, line};

const PAGE: u64 = 4096;
const HEADER: [&str; 10] = [
    "MACHINE", "HOSTNAME", "FAMILY", "FROM", "WRITTEN", "NEW", "SCANNED", "TOOK", "FOUND",
    "NOTICES",
];

#[derive(Args)]
pub struct Arguments {
    /// Print once and end.
    #[arg(long)]
    once: bool,
    /// Seconds between redraws.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u64).range(1..=3600))]
    interval: u64,
}

/// Each machine after the one it was forked from, when that one runs here.
fn as_tree(rows: &[Row]) -> Vec<(bool, &Row)> {
    let has_parent = |row: &Row| {
        row.parent
            .as_ref()
            .is_some_and(|p| rows.iter().any(|r| r.machine == p.machine))
    };
    let mut roots: Vec<&Row> = rows.iter().filter(|r| !has_parent(r)).collect();
    roots.sort_by(|a, b| (&a.family, &a.machine).cmp(&(&b.family, &b.machine)));
    let mut ordered = Vec::with_capacity(rows.len());
    for root in roots {
        ordered.push((false, root));
        let children = rows.iter().filter(|r| {
            has_parent(r) && r.parent.as_ref().is_some_and(|p| p.machine == root.machine)
        });
        ordered.extend(children.map(|child| (true, child)));
    }
    ordered
}

fn cells(fleet: &Fleet, child: bool, row: &Row) -> Vec<String> {
    let mark = if child { "└ " } else { "" };
    let unknown = || "?".to_owned();
    let last = row.last.as_ref();
    let found = match last {
        // Nothing found by a look that did not see everything is not "none".
        Some(l) if !l.complete && row.findings == 0 => unknown(),
        Some(_) => row.findings.to_string(),
        None => unknown(),
    };
    vec![
        format!("{mark}{}", cell(&row.machine)),
        row.hostname.as_deref().map_or_else(unknown, cell),
        row.family.clone().unwrap_or_else(unknown),
        row.parent
            .as_ref()
            .map_or_else(|| "-".into(), |p| show::kind(&p.how)),
        bytes(row.written_pages.saturating_mul(PAGE)),
        bytes(row.new_pages.saturating_mul(PAGE)),
        last.map_or_else(unknown, |l| show::age(fleet.now_ms.saturating_sub(l.at_ms))),
        last.map_or_else(unknown, |l| format!("{:.1}ms", l.millis)),
        found,
        row.notices.to_string(),
    ]
}

/// The screen as lines.
fn screen(fleet: &Fleet) -> Vec<String> {
    let families: std::collections::BTreeSet<&String> = fleet
        .machines
        .iter()
        .filter_map(|m| m.family.as_ref())
        .collect();
    let checks = if fleet.checks.is_empty() {
        "none (nothing is checked)".into()
    } else {
        fleet.checks.join(", ")
    };
    let mut lines = vec![
        format!(
            "underglass {}  up {}  machines {}  families {}  {} UTC",
            fleet.daemon_version,
            show::age(fleet.now_ms.saturating_sub(fleet.started_ms)),
            fleet.machines.len(),
            families.len(),
            show::clock(fleet.now_ms),
        ),
        format!("checks: {checks}  sandbox: {}", fleet.sandbox),
    ];
    if let Some(why) = &fleet.list_error {
        lines.push(format!("THE MACHINES CANNOT BE LISTED: {}", cell(why)));
    }
    let rows: Vec<Vec<String>> = as_tree(&fleet.machines)
        .into_iter()
        .map(|(child, row)| cells(fleet, child, row))
        .collect();
    lines.extend(output::columns(&HEADER, &rows));
    for row in fleet.machines.iter().filter(|m| m.findings > 0) {
        lines.push(format!(
            "{}: {} open; `underglass show {}`",
            cell(&row.machine),
            row.findings,
            cell(&row.machine)
        ));
    }
    lines
}

/// The width of the terminal on standard output.
fn width() -> Option<usize> {
    // SAFETY: the structure is written by the call and read only if it succeeds.
    let size = unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        (libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) == 0).then_some(size)
    };
    size.map(|s| usize::from(s.ws_col)).filter(|w| *w > 0)
}

fn fleet(context: &Context<'_>) -> std::result::Result<Fleet, Box<dyn std::error::Error>> {
    match context.daemon()?.call(Op::Fleet)? {
        Reply::Fleet(fleet) => Ok(*fleet),
        _ => Err(unexpected()),
    }
}

pub fn run(context: &Context<'_>, arguments: &Arguments) -> Result {
    let redraw = !arguments.once && !context.json && std::io::stdout().is_terminal();
    let mut drawn = false;
    loop {
        let seen = match fleet(context) {
            Ok(seen) => seen,
            // A screen already up waits for a daemon that is restarting.
            Err(error) if drawn => {
                eprint!("\r{}\x1b[K", cell(&error.to_string()));
                thread::sleep(Duration::from_secs(arguments.interval));
                continue;
            }
            Err(error) => return Err(error),
        };
        drawn = redraw;
        if context.json {
            output::json(&seen)?;
        } else if redraw {
            let most = width().unwrap_or(usize::MAX);
            // Home, then each line cleared to its end: no flicker.
            let mut text = String::from("\x1b[H");
            for row in screen(&seen) {
                text.extend(row.chars().take(most));
                text.push_str("\x1b[K\n");
            }
            text.push_str("\x1b[J");
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()?;
        } else {
            for row in screen(&seen) {
                line(&row)?;
            }
        }
        if arguments.once || context.json {
            let findings = seen.machines.iter().map(|m| m.findings).sum();
            let complete = seen.list_error.is_none()
                && seen
                    .machines
                    .iter()
                    .all(|m| m.last.as_ref().is_some_and(|l| l.complete));
            return Ok(Exit::of(findings, complete));
        }
        thread::sleep(Duration::from_secs(arguments.interval));
    }
}
