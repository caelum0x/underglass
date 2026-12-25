//! `underglass show`, and how a scanned machine is printed everywhere. What a
//! guest wrote goes through `printable` before it reaches the terminal.

use ug_daemon::ledger::{Noticed, Tracked};
use ug_daemon::notice::Notice;
use ug_daemon::proto::{Detail, Op, Reply};
use ug_daemon::report::{FindingRecord, ScanReport};

use super::{Context, Exit, Result, unexpected};
use crate::output::{self, bytes, cell, line};

/// `12s`, `5m`, `3h`, `2d`.
pub fn age(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    match seconds {
        0..120 => format!("{seconds}s"),
        120..7200 => format!("{}m", seconds / 60),
        7200..172_800 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// The time of day in UTC.
pub fn clock(at_ms: u64) -> String {
    let seconds = at_ms / 1000 % 86_400;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn kind<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        _ => "?".into(),
    }
}

pub fn finding(finding: &FindingRecord) -> String {
    let mut text = format!(
        "{} {}: {}",
        finding.kind,
        cell(&finding.subject),
        cell(&finding.detail)
    );
    if let Some(pid) = finding.pid {
        text.push_str(&format!(" [pid {pid}]"));
    }
    if !finding.missing_from.is_empty() {
        text.push_str(&format!(
            " [seen in {}, missing from {}]",
            finding.seen_in.join(", "),
            finding.missing_from.join(", ")
        ));
    }
    text
}

pub fn notice(notice: &Notice) -> String {
    let times = if notice.count > 1 {
        format!(" (x{})", notice.count)
    } else {
        String::new()
    };
    format!("{}: {}{times}", kind(&notice.signal), cell(&notice.line))
}

fn open(tracked: &[Tracked]) -> Result {
    for one in tracked {
        line(&format!(
            "  FOUND   {} (first seen {} UTC)",
            finding(&one.finding),
            clock(one.first_seen_ms)
        ))?;
    }
    Ok(Exit::Clean)
}

fn noticed(notices: &[Noticed]) -> Result {
    for one in notices {
        line(&format!("  NOTICE  {}", notice(&one.notice)))?;
    }
    Ok(Exit::Clean)
}

/// A scan made by this process.
pub fn report(target: &str, report: &ScanReport) -> Result {
    let guest = report.guest.as_ref();
    let host = guest.map_or_else(|| "?".into(), |g| cell(&g.hostname));
    line(&format!(
        "{}  host {host}  {:.1} ms, {} read",
        cell(target),
        report.millis,
        bytes(report.bytes_read)
    ))?;
    for found in &report.findings {
        line(&format!("  FOUND   {}", finding(found)))?;
    }
    for one in &report.notices {
        line(&format!("  NOTICE  {}", notice(one)))?;
    }
    for check in &report.checks {
        match &check.error {
            Some(why) => line(&format!("  UNCHECKED {}: {}", check.name, cell(why)))?,
            None => line(&format!(
                "  checked {} ({} found, {:.1} ms)",
                check.name, check.findings, check.millis
            ))?,
        };
    }
    if let Some(why) = &report.error {
        line(&format!("  UNREAD  {}", cell(why)))?;
    }
    if let Some(why) = &report.log_error {
        line(&format!("  UNCHECKED kernel log: {}", cell(why)))?;
    }
    Ok(Exit::Clean)
}

/// A machine as the daemon knows it.
pub fn detail(detail: &Detail) -> Result {
    let row = &detail.row;
    line(&format!(
        "{}  host {}  kernel {}  memory {}  family {}",
        cell(&row.machine),
        row.hostname.as_deref().map_or_else(|| "?".into(), cell),
        row.release.as_deref().map_or_else(|| "?".into(), cell),
        bytes(row.size),
        row.family.as_deref().unwrap_or("?"),
    ))?;
    if let Some(parent) = &row.parent {
        line(&format!(
            "  forked from {} ({})",
            cell(&parent.machine),
            kind(&parent.how)
        ))?;
    }
    if let Some(last) = &row.last {
        line(&format!(
            "  scanned at {} UTC in {:.1} ms, {} read, {}",
            clock(last.at_ms),
            last.millis,
            bytes(last.bytes_read),
            if last.complete {
                "everything checked"
            } else {
                "not everything checked"
            }
        ))?;
        if let Some(why) = &last.trouble {
            line(&format!("  UNCHECKED {}", cell(why)))?;
        }
    } else {
        line("  not scanned yet")?;
    }
    open(&detail.open)?;
    noticed(&detail.noticed)?;
    for command in &detail.quarantine {
        line(&format!("  to put it aside: {command}"))?;
    }
    Ok(Exit::Clean)
}

pub fn run(context: &Context<'_>, machine: &str) -> Result {
    let op = Op::Machine {
        machine: machine.to_owned(),
    };
    let Reply::Machine(found) = context.daemon()?.call(op)? else {
        return Err(unexpected());
    };
    if context.json {
        output::json(&found)?;
    } else {
        detail(&found)?;
    }
    let complete = found.row.last.as_ref().is_some_and(|l| l.complete);
    Ok(Exit::of(found.open.len(), complete))
}
