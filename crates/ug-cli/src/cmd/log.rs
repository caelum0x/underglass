use ug_session::{Session, Target};

use super::{Exit, Result};
use crate::output;

/// A record as `dmesg` prints it: a further line of one text is indented under
/// the first, so that it cannot pass for a record of its own.
fn shown(time_ns: u64, text: &str) -> String {
    let seconds = time_ns / 1_000_000_000;
    let micros = time_ns / 1_000 % 1_000_000;
    let stamp = format!("[{seconds:5}.{micros:06}] ");
    let below = format!("\n{:1$}", "", stamp.len());
    stamp + &output::printable(text).replace('\n', &below)
}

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
        output::line(&shown(record.time_ns, &record.text))?;
    }
    if log.skipped > 0 {
        eprintln!(
            "underglass: {} records were being written or gone",
            log.skipped
        );
    }
    Ok(Exit::Clean)
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn a_text_of_two_lines_cannot_make_a_second_record() {
        let two = shown(450_979_000, "first\n[    9.000000] not a record");
        assert_eq!(
            two,
            "[    0.450979] first\n               [    9.000000] not a record"
        );
    }
}
