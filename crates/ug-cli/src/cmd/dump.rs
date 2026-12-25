use std::path::Path;

use ug_session::{Session, Target};

use super::Result;
use crate::output;

pub fn run(session: &Session, target: &str, file: &Path, json: bool) -> Result {
    let memory = session.open(&Target::parse(target))?;
    let summary = ug_mem::write_dump(memory.as_ref(), file)?;
    if json {
        return output::json(&summary);
    }
    output::line(&format!(
        "{}: {} of memory, {} of it not zero",
        file.display(),
        output::bytes(summary.bytes),
        output::bytes(summary.held_bytes)
    ))
}
