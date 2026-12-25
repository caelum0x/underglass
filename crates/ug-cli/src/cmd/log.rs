use ug_session::{Session, Target};

use super::Result;
use crate::output;

pub fn run(session: &Session, target: &str, last: Option<usize>, json: bool) -> Result {
    let kernel = session.kernel(&Target::parse(target))?;
    let mut log = ug_kernel::read_log(&kernel)?;
    if let Some(last) = last {
        log.records.drain(..log.records.len().saturating_sub(last));
    }
    if json {
        return output::json(&log);
    }
    for record in &log.records {
        let seconds = record.time_ns / 1_000_000_000;
        let micros = record.time_ns / 1_000 % 1_000_000;
        // One record, one line: a text with line ends must not fake records.
        let text = output::printable(&record.text).replace('\n', "\\n");
        output::line(&format!("[{seconds:5}.{micros:06}] {text}"))?;
    }
    if log.skipped > 0 {
        eprintln!(
            "underglass: {} records were being written or gone",
            log.skipped
        );
    }
    Ok(())
}
