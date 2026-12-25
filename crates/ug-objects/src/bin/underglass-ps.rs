//! `underglass ps`: the processes of a machine, seen from outside, with those
//! the machine itself no longer lists.

use std::collections::BTreeMap;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use serde::Serialize;
use ug_kernel::Kernel;
use ug_objects::cli::{self, Common, Result};
use ug_objects::detail::{self, Detail};
use ug_objects::task::{self, Task, TaskView};

#[derive(Clone, Copy, ValueEnum)]
enum View {
    TaskList,
    PidIndex,
    Slabs,
    RunQueues,
}

/// The processes of a machine, read from outside.
#[derive(Parser)]
#[command(name = "underglass ps")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// Every thread, not one line per process.
    #[arg(long)]
    threads: bool,
    /// Only what this one view shows.
    #[arg(long)]
    view: Option<View>,
}

#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    detail: Detail,
    /// Views that hold every living task and do not hold this one.
    hidden_from: Vec<&'static str>,
}

fn view(chosen: View) -> TaskView {
    match chosen {
        View::TaskList => TaskView::TaskList,
        View::PidIndex => TaskView::PidIndex,
        View::Slabs => TaskView::Slabs,
        View::RunQueues => TaskView::RunQueues,
    }
}

/// Every living task any view has, and which views have it.
fn all(kernel: &Kernel, views: &[TaskView]) -> Result<Vec<(Task, Vec<&'static str>)>> {
    let mut found: BTreeMap<u64, (Task, Vec<TaskView>)> = BTreeMap::new();
    for view in views {
        for task in task::tasks(kernel, *view)? {
            let entry = found
                .entry(task.process.address)
                .or_insert((task, Vec::new()));
            entry.1.push(*view);
        }
    }
    let complete = [TaskView::TaskList, TaskView::PidIndex];
    let mut tasks: Vec<(Task, Vec<&'static str>)> = found
        .into_values()
        // A task only the slabs know and that is not alive has ended.
        .filter(|(task, seen)| task.alive() || seen.iter().any(|v| complete.contains(v)))
        .map(|(task, seen)| {
            let missing: Vec<&str> = complete
                .iter()
                .filter(|v| views.contains(v) && !seen.contains(v) && task.alive())
                .map(|v| v.name())
                .collect();
            (task, missing)
        })
        .collect();
    tasks.sort_by_key(|(task, _)| (task.process.pid, task.process.address));
    Ok(tasks)
}

fn row(detail: &Detail, hidden_from: &[&str], threads: bool) -> Vec<String> {
    let p = &detail.task.process;
    let command = match &detail.command_line {
        Some(line) if !line.is_empty() => line.clone(),
        _ => format!("[{}]", p.command),
    };
    let mut cells = vec![p.pid.to_string(), detail.namespace_pid.to_string()];
    if threads {
        cells.push(p.tgid.to_string());
    }
    cells.extend([
        p.parent.to_string(),
        detail.credentials.uid[0].to_string(),
        detail.task.letter().to_string(),
        format!("{:.1}", detail.started_seconds),
        if hidden_from.is_empty() {
            command
        } else {
            format!("{command}  HIDDEN from {}", hidden_from.join(", "))
        },
    ]);
    cells
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let views = match arguments.view {
        Some(chosen) => vec![view(chosen)],
        None => TaskView::ALL.to_vec(),
    };
    let mut rows = Vec::new();
    for (task, hidden_from) in all(&kernel, &views)? {
        if !arguments.threads && task.process.pid != task.process.tgid && hidden_from.is_empty() {
            continue;
        }
        // Ended between the list and now.
        let Ok(detail) = detail::detail(&kernel, task.process.address) else {
            continue;
        };
        rows.push(Row {
            detail,
            hidden_from,
        });
    }
    if arguments.common.json {
        cli::json(&rows)?;
        return Ok(0);
    }
    // NSPID: the number as the process's own container counts it.
    let mut header = vec!["PID", "NSPID"];
    if arguments.threads {
        header.push("TGID");
    }
    header.extend(["PPID", "UID", "STATE", "STARTED", "COMMAND"]);
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| row(&r.detail, &r.hidden_from, arguments.threads))
        .collect();
    cli::table(&header, &cells)?;
    Ok(0)
}

fn main() -> ExitCode {
    cli::main("ps", || run(Arguments::parse()))
}
