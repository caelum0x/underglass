//! One look at one machine: find its kernel, ask who it is, run every check
//! twice where it found something, and read what its log says went wrong.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Instant;

use ug_kernel::{Check, Kernel, KernelError, confirmed};
use ug_mem::GuestPhys;
use ug_session::Session;

use crate::family::fingerprint;
use crate::notice::{self, Notice};
use crate::report::{CheckRun, FindingRecord, ScanReport};

fn millis(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// Runs one check. What it reads is the guest's to choose: a walk that panics
/// on it is that check's failure and not the daemon's end.
fn run(kernel: &Kernel, check: &dyn Check, report: &mut ScanReport) {
    let began = Instant::now();
    let answer = catch_unwind(AssertUnwindSafe(|| confirmed(kernel, check)));
    let (error, findings) = match answer {
        Ok(Ok(findings)) => (None, findings),
        Ok(Err(error)) => (Some(error.to_string()), Vec::new()),
        Err(_) => (Some("the check crashed on this memory".into()), Vec::new()),
    };
    report.checks.push(CheckRun {
        name: check.name().to_owned(),
        error,
        findings: findings.len(),
        millis: millis(began),
    });
    let records = findings
        .into_iter()
        .map(|finding| FindingRecord::new(check.name(), finding));
    report.findings.extend(records);
}

fn signals(kernel: &Kernel) -> Result<Vec<Notice>, KernelError> {
    let mut notices = notice::from_log(&ug_kernel::read_log(kernel)?.records);
    // A kernel without the variable has no flags to tell.
    if let Ok(address) = kernel.symbol("tainted_mask") {
        notices.extend(notice::from_taint(kernel.u64(address)?));
    }
    Ok(notices)
}

pub fn scan(
    session: &Session,
    memory: Arc<dyn GuestPhys>,
    checks: &[Box<dyn Check>],
    at_ms: u64,
) -> ScanReport {
    let began = Instant::now();
    let mut report = ScanReport {
        at_ms,
        ..ScanReport::default()
    };
    match session.attach(memory.clone()) {
        Ok(kernel) => {
            report.family = Some(fingerprint(&kernel.bases()));
            match ug_kernel::identity(&kernel) {
                Ok(identity) => report.guest = Some(identity.into()),
                Err(error) => report.error = Some(format!("identity: {error}")),
            }
            for check in checks {
                run(&kernel, check.as_ref(), &mut report);
            }
            match catch_unwind(AssertUnwindSafe(|| signals(&kernel))) {
                Ok(Ok(notices)) => report.notices = notices,
                Ok(Err(error)) => report.log_error = Some(error.to_string()),
                Err(_) => report.log_error = Some("reading it crashed".into()),
            }
        }
        Err(error) => report.error = Some(error.to_string()),
    }
    let cost = memory.stats();
    report.bytes_read = cost.bytes_read;
    report.reads = cost.reads;
    report.millis = millis(began);
    report
}
