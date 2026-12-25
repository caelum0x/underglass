//! `underglass sandbox`: shows on this kernel what the daemon can no longer do.

use ug_daemon::sandbox::probe;

use super::{Context, Exit, Result};
use crate::output::{self, line};

pub fn run(context: &Context<'_>) -> Result {
    let probes = probe(&context.settings()?.source.device)?;
    let holds = probes.iter().all(|p| p.holds);
    if context.json {
        output::json(&probes)?;
    } else {
        for one in &probes {
            let mark = if one.holds { "HOLDS" } else { "BROKEN" };
            line(&format!("{mark:6}  {}: {}", one.what, one.got))?;
        }
        if holds {
            line("the daemon's lock-down holds on this kernel")?;
        }
    }
    if holds {
        Ok(Exit::Clean)
    } else {
        Err("the lock-down does not hold on this kernel".into())
    }
}
