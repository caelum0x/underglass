//! `underglass metrics`: the daemon's numbers, for a scrape script.

use ug_daemon::proto::{Op, Reply};

use super::{Context, Exit, Result, unexpected};
use crate::output;

pub fn run(context: &Context<'_>) -> Result {
    let Reply::Metrics { text } = context.daemon()?.call(Op::Metrics)? else {
        return Err(unexpected());
    };
    if context.json {
        output::json(&serde_json::json!({ "text": text }))?;
    } else {
        output::line(text.trim_end())?;
    }
    Ok(Exit::Clean)
}
