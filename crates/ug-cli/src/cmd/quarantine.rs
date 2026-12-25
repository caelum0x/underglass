//! `underglass quarantine`: prints what to run. Underglass changes no machine.

use serde::Serialize;
use ug_daemon::proto::{Op, Reply};
use ug_daemon::quarantine::commands;

use super::{Context, Exit, Result, show};
use crate::output::{self, line};

#[derive(Serialize)]
struct Advice {
    machine: String,
    /// Why, as far as the daemon knows.
    open: Vec<String>,
    commands: Vec<String>,
}

pub fn run(context: &Context<'_>, machine: &str) -> Result {
    let op = Op::Machine {
        machine: machine.to_owned(),
    };
    // The commands are of use without a daemon too.
    let known = context.daemon().and_then(|mut d| Ok(d.call(op)?));
    let (machine, open) = match known {
        Ok(Reply::Machine(detail)) => (
            detail.row.machine.clone(),
            detail
                .open
                .iter()
                .map(|t| show::finding(&t.finding))
                .collect(),
        ),
        _ => (machine.to_owned(), Vec::new()),
    };
    let advice = Advice {
        commands: commands(&machine),
        machine,
        open,
    };
    if advice.commands.is_empty() {
        return Err("that is not a machine id".into());
    }
    if context.json {
        output::json(&advice)?;
        return Ok(Exit::Clean);
    }
    for why in &advice.open {
        line(&format!("# {why}"))?;
    }
    line(
        "# Not run for you. In this order the evidence is kept: a point, then the way out is cut.",
    )?;
    line("# The net is eth0 here; `vx machine get` shows the machine's own.")?;
    for command in &advice.commands {
        line(command)?;
    }
    Ok(Exit::Clean)
}
