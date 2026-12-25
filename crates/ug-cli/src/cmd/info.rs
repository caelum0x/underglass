use serde::Serialize;
use ug_kernel::{Bases, Identity};
use ug_mem::Stats;
use ug_session::{Session, Target};

use super::{Exit, Result};
use crate::output;

#[derive(Serialize)]
struct Info {
    profile: String,
    identity: Identity,
    bases: Bases,
    memory_bytes: u64,
    own_bytes: u64,
    read: Stats,
    milliseconds: f64,
}

pub fn run(session: &Session, target: &str, json: bool) -> Result {
    let memory = session.open(&Target::parse(target))?;
    let began = std::time::Instant::now();
    let kernel = session.attach(memory.clone())?;
    let identity = ug_kernel::identity(&kernel)?;
    let milliseconds = began.elapsed().as_secs_f64() * 1000.0;
    let info = Info {
        profile: kernel.profile().id(),
        identity,
        bases: kernel.bases(),
        memory_bytes: memory.size(),
        own_bytes: memory.written()?.iter().map(|run| run.len).sum(),
        read: memory.stats(),
        milliseconds,
    };
    if json {
        return output::json(&info);
    }
    let i = &info.identity;
    let b = &info.bases;
    let uptime = i
        .uptime_seconds
        .map_or("unknown".into(), |s| format!("{s} s"));
    for text in [
        format!("hostname      {}", i.hostname),
        format!("kernel        {} (profile {})", i.release, info.profile),
        format!("processors    {}", i.processors),
        format!("memory        {}", output::bytes(i.memory_bytes)),
        format!("uptime        {uptime}"),
        format!("command line  {}", i.command_line),
        format!(
            "kernel code   physical {:#x}, slid by {:#x}",
            b.text_physical, b.slide
        ),
        format!("page table    {:#x}, {} levels", b.page_table, b.levels),
        format!("own layer     {}", output::bytes(info.own_bytes)),
        format!(
            "found in      {:.1} ms, {} read in {} calls",
            info.milliseconds,
            output::bytes(info.read.bytes_read),
            info.read.reads
        ),
    ] {
        output::line(&output::printable(&text))?;
    }
    Ok(Exit::Clean)
}
