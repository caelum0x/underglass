//! `underglass watch`: the daemon's events as they come. It keeps its place by
//! number: a daemon that restarts is asked again from there, so nothing is
//! told twice and nothing kept by the daemon is missed.

use std::thread;
use std::time::{Duration, Instant};

use clap::Args;
use ug_daemon::book::{Event, What};
use ug_daemon::client::{Client, ClientError};
use ug_daemon::proto::{Op, Reply};

use super::{Context, Exit, Result, show, unexpected};
use crate::output::{self, cell, line};

#[derive(Args)]
pub struct Arguments {
    /// Start with the events after this number.
    #[arg(long, conflicts_with = "all")]
    since: Option<u64>,
    /// Start with everything the daemon still keeps.
    #[arg(long)]
    all: bool,
    /// End after this many seconds.
    #[arg(long = "for", value_name = "SECONDS")]
    lasting: Option<u64>,
    /// End after this many events.
    #[arg(long)]
    count: Option<usize>,
}

pub fn told(event: &Event) -> String {
    let what = match &event.what {
        What::Came { size } => format!("came, {}", output::bytes(*size)),
        What::Went => "went".into(),
        What::Captured => "captured or merged".into(),
        What::Restarted => "booted again".into(),
        What::Found { finding, .. } => format!("FOUND {}", show::finding(&finding.finding)),
        What::Cleared { finding, why } => format!(
            "cleared ({}) {}",
            show::kind(why),
            show::finding(&finding.finding)
        ),
        What::Notice { notice } => format!("NOTICE {}", show::notice(&notice.notice)),
        What::ScanFailed { error } => format!("not all checked: {}", cell(error)),
        What::ScanRecovered => "all checked again".into(),
    };
    format!(
        "{} #{} {} {what}",
        show::clock(event.at_ms),
        event.seq,
        cell(&event.machine)
    )
}

fn print(event: &Event, json: bool) -> Result {
    if json {
        // One object a line, so that a reader can take them as they come.
        line(&serde_json::to_string(event)?)?;
    } else {
        line(&told(event))?;
        if let What::Found { quarantine, .. } = &event.what {
            for command in quarantine {
                line(&format!("    to put it aside: {command}"))?;
            }
        }
    }
    Ok(Exit::Clean)
}

pub fn run(context: &Context<'_>, arguments: &Arguments) -> Result {
    let until = arguments
        .lasting
        .map(|s| Instant::now() + Duration::from_secs(s));
    let mut daemon = Some(context.daemon()?);
    let mut since = match (arguments.since, arguments.all) {
        (Some(since), _) => since,
        (None, true) => 0,
        (None, false) => match daemon.as_mut().map(|d| d.call(Op::Fleet)) {
            Some(Ok(Reply::Fleet(fleet))) => fleet.next_seq,
            Some(Err(error)) => return Err(error.into()),
            _ => return Err(unexpected()),
        },
    };
    let (mut seen, mut found) = (0usize, 0usize);
    let done = |seen: usize| arguments.count.is_some_and(|most| seen >= most);
    while !done(seen) {
        let left = until.map(|u| u.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left.is_zero()) {
            break;
        }
        let wait_ms = left.map_or(10_000, |l| l.as_millis().min(10_000) as u64);
        let answer = match &mut daemon {
            Some(connected) => connected.call(Op::Events { since, wait_ms }),
            None => Client::connect(&context.settings()?.daemon.socket).map(|client| {
                daemon = Some(client);
                Reply::Events {
                    events: Vec::new(),
                    next: since,
                    missed: 0,
                }
            }),
        };
        match answer {
            Ok(Reply::Events {
                events,
                next,
                missed,
            }) => {
                if missed > 0 {
                    eprintln!("underglass: {missed} events were dropped before they were read");
                }
                for event in events {
                    found += usize::from(matches!(event.what, What::Found { .. }));
                    seen += 1;
                    print(&event, context.json)?;
                    if done(seen) {
                        break;
                    }
                }
                since = next;
            }
            Ok(_) => return Err(unexpected()),
            Err(ClientError::Refused { message, .. }) => return Err(message.into()),
            // The daemon went away: wait for it and go on from the same number.
            Err(error) => {
                if daemon.take().is_some() {
                    eprintln!("underglass: {error}; waiting for the daemon");
                }
                thread::sleep(Duration::from_millis(500));
            }
        }
    }
    Ok(Exit::of(found, true))
}
