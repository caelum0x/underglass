//! A task that one view shows and another does not. The kernel puts a task on
//! its list and into its index together and takes it out of both together, so
//! one that is alive and missing from either was taken out by something else.

use std::collections::{BTreeMap, BTreeSet};

use ug_kernel::{Check, Finding, Kernel, KernelError, Kind};

use super::{Task, TaskView, read_task};

pub struct HiddenProcess;

/// The views that must hold every living task.
const COMPLETE: [TaskView; 2] = [TaskView::TaskList, TaskView::PidIndex];

fn finding(task: &Task, seen: Vec<&str>, missing: Vec<&str>) -> Finding {
    let p = &task.process;
    let mut finding = Finding::new(
        Kind::HiddenProcess,
        // The address is part of the name: two looks must have seen one task.
        format!("{} at {:#x}", p.command, p.address),
        format!(
            "{} {} (pid {}, uid {}) is alive and missing from {}: something took it out",
            if p.kernel_thread {
                "kernel thread"
            } else {
                "process"
            },
            p.command,
            p.pid,
            p.uid,
            missing.join(" and "),
        ),
    );
    finding.address = Some(p.address);
    finding.pid = Some(p.pid);
    finding.seen_in = seen.into_iter().map(str::to_owned).collect();
    finding.missing_from = missing.into_iter().map(str::to_owned).collect();
    finding
}

impl Check for HiddenProcess {
    fn name(&self) -> &'static str {
        "hidden-process"
    }

    fn run(&self, kernel: &Kernel) -> Result<Vec<Finding>, KernelError> {
        let mut views: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
        // The independent views first: a task born after them cannot be a
        // candidate, and one that ends after them is read again below.
        for view in [
            TaskView::Slabs,
            TaskView::RunQueues,
            TaskView::PidIndex,
            TaskView::TaskList,
        ] {
            let found = view.addresses(kernel)?;
            views.insert(view.name(), found.into_iter().collect());
        }
        let everywhere: BTreeSet<u64> = views.values().flatten().copied().collect();
        let listed: Vec<(u32, u64)> = views[TaskView::TaskList.name()]
            .union(&views[TaskView::PidIndex.name()])
            .filter_map(|address| read_task(kernel, *address).ok())
            .map(|task| (task.process.pid, task.started))
            .collect();
        let mut findings = Vec::new();
        for address in everywhere {
            let holds = |view: &TaskView| views[view.name()].contains(&address);
            if COMPLETE.iter().all(holds) {
                continue;
            }
            // Read now, after the lists: a task that ended meanwhile says so.
            let Ok(task) = read_task(kernel, address) else {
                continue;
            };
            // A child still being made is a copy of its parent, number and
            // time of birth included, until the kernel gives it its own.
            let copy =
                !COMPLETE.iter().any(holds) && listed.contains(&(task.process.pid, task.started));
            if !task.alive() || copy {
                continue;
            }
            let seen = TaskView::ALL.iter().filter(|v| holds(v)).map(|v| v.name());
            let missing = COMPLETE.iter().filter(|v| !holds(v)).map(|v| v.name());
            findings.push(finding(&task, seen.collect(), missing.collect()));
        }
        Ok(findings)
    }
}
