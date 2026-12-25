//! `underglass proc`: one process from every side: who it is, what it holds
//! open, what it has mapped and where in the kernel it stands.

use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use ug_objects::cli::{self, Common, Result};
use ug_objects::detail::{self, Detail, Mapping, OpenFile};
use ug_objects::task;
use ug_objects::wait::{Stack, Unwinder};

/// One process of a machine, read from outside.
#[derive(Parser)]
#[command(name = "underglass proc")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// Its number inside the machine.
    pid: u32,
}

#[derive(Serialize)]
struct Process {
    #[serde(flatten)]
    detail: Detail,
    files: Vec<OpenFile>,
    mappings: Vec<Mapping>,
    stack: Stack,
}

fn who(process: &Process) -> Result {
    let d = &process.detail;
    let p = &d.task.process;
    let text = |value: &Option<String>| value.clone().unwrap_or_else(|| "-".into());
    let namespaces: Vec<String> = d
        .namespaces
        .iter()
        .map(|n| format!("{} {}", n.kind, n.number))
        .collect();
    for line in [
        format!(
            "process       {} (pid {}, {} threads, state {})",
            p.command,
            p.pid,
            d.threads,
            d.task.letter()
        ),
        format!("parent        {}", p.parent),
        format!(
            "in namespace  pid {}, parent {}",
            d.namespace_pid, d.namespace_parent
        ),
        format!("uid           {:?}", d.credentials.uid),
        format!("gid           {:?}", d.credentials.gid),
        format!("capabilities  {:016x}", d.credentials.capabilities),
        format!("started       {:.1} s after boot", d.started_seconds),
        format!("command line  {}", text(&d.command_line)),
        format!("executable    {}", text(&d.executable)),
        format!("directory     {}", text(&d.directory)),
        format!("cgroup        {}", text(&d.cgroup)),
        format!("namespaces    {}", namespaces.join(", ")),
    ] {
        cli::line(&line)?;
    }
    Ok(())
}

fn files(files: &[OpenFile]) -> Result {
    cli::heading("open files")?;
    for f in files {
        let socket = f.socket.as_ref().map_or(String::new(), |s| {
            let end = |e: &Option<String>| e.clone().unwrap_or_else(|| "-".into());
            format!(
                "  {} {} {}  {} -> {}",
                s.family,
                s.kind,
                s.state.unwrap_or(""),
                end(&s.local),
                end(&s.remote),
            )
        });
        cli::line(&format!("  {:>3} {}{socket}", f.descriptor, f.target))?;
    }
    Ok(())
}

fn mappings(mappings: &[Mapping]) -> Result {
    cli::heading("mapped memory")?;
    for m in mappings {
        let mark = if m.anonymous_code {
            format!(
                "  ANONYMOUS CODE, {} pages present",
                m.present_pages.unwrap_or(0)
            )
        } else {
            String::new()
        };
        cli::line(&format!(
            "  {:012x}-{:012x} {} {:08x}  {}{mark}",
            m.start,
            m.end,
            m.permissions,
            m.offset,
            m.name.as_deref().unwrap_or(""),
        ))?;
    }
    Ok(())
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let found = task::find(&kernel, arguments.pid)?;
    let address = found
        .ok_or_else(|| format!("no process {}", arguments.pid))?
        .process
        .address;
    let process = Process {
        detail: detail::detail(&kernel, address)?,
        files: detail::open_files(&kernel, address)?,
        mappings: detail::mappings(&kernel, address)?,
        stack: Unwinder::new(&kernel)?.stack(address)?,
    };
    if arguments.common.json {
        cli::json(&process)?;
        return Ok(0);
    }
    who(&process)?;
    files(&process.files)?;
    mappings(&process.mappings)?;
    cli::heading("kernel stack")?;
    if process.stack.frames.is_empty() {
        cli::line("  running on a processor: its registers are not in memory")?;
    }
    for f in &process.stack.frames {
        let module = f
            .module
            .as_ref()
            .map_or(String::new(), |m| format!(" [{m}]"));
        cli::line(&format!("  {}+{:#x}{module}", f.function, f.offset))?;
    }
    Ok(0)
}

fn main() -> ExitCode {
    cli::main("proc", || run(Arguments::parse()))
}
