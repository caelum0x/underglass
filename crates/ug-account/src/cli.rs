//! What the four commands of this crate share.

use std::path::PathBuf;

use ug_kernel::Kernel;
use ug_objects::cli::{Result, heading, line};
use ug_session::{Session, Target};

use crate::report::{Report, size};

/// Profiles given on the command line, then the built-in ones.
pub fn session(profile: &[PathBuf]) -> Result<Session> {
    Ok(Session::new(profile)?)
}

/// The kernel of a machine or a dump, and whether it is a running machine.
pub fn open(session: &Session, target: &str) -> Result<(Kernel, bool)> {
    let target = Target::parse(target);
    let live = matches!(target, Target::Machine(_));
    Ok((session.kernel(&target)?, live))
}

/// The kinds of a report and the largest owners of each.
pub fn print_report(report: &Report) -> Result {
    for sum in &report.kinds {
        heading(&format!("{:>10}  {}", size(sum.bytes), sum.title))?;
        let shown: u64 = sum.owners.iter().map(|o| o.bytes).sum();
        for owner in &sum.owners {
            let name = owner.owner.shown();
            // A kind with one owner of its own name says it once.
            if sum.owners.len() > 1 || name != sum.title {
                line(&format!("            {:>10}  {name}", size(owner.bytes)))?;
            }
        }
        if sum.bytes > shown {
            line(&format!(
                "            {:>10}  everything else",
                size(sum.bytes - shown)
            ))?;
        }
    }
    Ok(())
}
