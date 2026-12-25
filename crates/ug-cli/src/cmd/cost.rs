//! `underglass cost`: reads each machine whole through the view that shares the
//! parent, and checks every page against a direct read of the same machine.

use super::Result;

#[cfg(not(target_os = "linux"))]
pub fn run(_: &[String], _: bool) -> Result {
    Err("this needs a virtax worker (Linux)".into())
}

#[cfg(target_os = "linux")]
pub use linux::run;

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use serde::Serialize;
    use ug_mem::virtax::{RegionSource, regions};
    use ug_mem::{ForkSource, GuestPhys, MemError, Memory, PAGE, Parent, Region, RunSet, pick};

    use super::Result;
    use crate::cmd::Exit;
    use crate::output;

    const AT_ONCE: u64 = 4 << 20;

    #[derive(Serialize)]
    struct Cost {
        machine: String,
        memory_bytes: u64,
        own_bytes: u64,
        /// Read through the module; the rest came from the shared parent.
        from_machine_bytes: u64,
        view_milliseconds: f64,
        direct_milliseconds: f64,
        /// Pages that differ between the two reads because the machine wrote them.
        changed_pages: u64,
        /// Pages that differ and the machine never wrote: the view is wrong there.
        wrong_pages: u64,
    }

    /// One chunk as `memory` shows it; the hole below 4 GiB stays zeros.
    fn chunk(
        memory: &dyn GuestPhys,
        at: u64,
        into: &mut [u8],
        spent: &mut Duration,
    ) -> std::result::Result<(), MemError> {
        let began = Instant::now();
        into.fill(0);
        let read = memory.read(at, into);
        *spent += began.elapsed();
        match read {
            Err(MemError::OutOfRange { .. }) => Ok(()),
            other => other,
        }
    }

    /// Reads the machine through the view and directly, a chunk at a time, so
    /// that a machine of any size is measured in a few megabytes.
    fn measure(
        control: &Arc<ug_abi::Control>,
        region: &Region,
        parent: &Arc<Parent>,
    ) -> std::result::Result<Cost, MemError> {
        let source = RegionSource::open(control.clone(), region)?;
        let view = Memory::new(ForkSource::new(source, parent.clone())?);
        let direct = Memory::new(RegionSource::open(control.clone(), region)?);
        let size = view.size();
        let mut seen = vec![0; AT_ONCE as usize];
        let mut truth = vec![0; AT_ONCE as usize];
        let (mut view_time, mut direct_time) = (Duration::ZERO, Duration::ZERO);
        let mut differing = Vec::new();
        for at in (0..size).step_by(AT_ONCE as usize) {
            let take = AT_ONCE.min(size - at) as usize;
            chunk(&view, at, &mut seen[..take], &mut view_time)?;
            chunk(&direct, at, &mut truth[..take], &mut direct_time)?;
            let pages = seen[..take].chunks(PAGE as usize);
            let pages = pages.zip(truth[..take].chunks(PAGE as usize));
            for (index, (a, b)) in pages.enumerate() {
                if a != b {
                    differing.push(at + index as u64 * PAGE);
                }
            }
        }
        view.refresh()?;
        // Asked after both reads: a page written meanwhile is in it.
        let own = RunSet::new(direct.written()?);
        let changed = differing.iter().filter(|page| own.contains(**page)).count() as u64;
        Ok(Cost {
            machine: region.machine().to_owned(),
            memory_bytes: region.size,
            own_bytes: own.bytes(),
            from_machine_bytes: view.source().fork_bytes(),
            view_milliseconds: view_time.as_secs_f64() * 1000.0,
            direct_milliseconds: direct_time.as_secs_f64() * 1000.0,
            changed_pages: changed,
            wrong_pages: differing.len() as u64 - changed,
        })
    }

    pub fn run(machines: &[String], json: bool) -> Result {
        let control = Arc::new(ug_abi::Control::open()?);
        let all = regions(&control)?;
        let parent = Parent::new();
        let mut costs = Vec::new();
        for wanted in machines {
            costs.push(measure(&control, pick(&all, wanted)?, &parent)?);
        }
        if json {
            return output::json(&costs);
        }
        let rows: Vec<Vec<String>> = costs
            .iter()
            .map(|c| {
                vec![
                    c.machine.clone(),
                    output::bytes(c.memory_bytes),
                    output::bytes(c.own_bytes),
                    output::bytes(c.from_machine_bytes),
                    format!("{:.0} ms", c.view_milliseconds),
                    format!("{:.0} ms", c.direct_milliseconds),
                    c.changed_pages.to_string(),
                    c.wrong_pages.to_string(),
                ]
            })
            .collect();
        output::table(
            &[
                "MACHINE", "MEMORY", "OWN", "READ", "VIEW", "DIRECT", "CHANGED", "WRONG",
            ],
            &rows,
        )?;
        if costs.iter().any(|c| c.wrong_pages > 0) {
            return Err("these machines do not share the parent they were taken to share".into());
        }
        Ok(Exit::Clean)
    }
}
