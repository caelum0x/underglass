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
    use std::time::Instant;

    use serde::Serialize;
    use ug_mem::virtax::{RegionSource, regions};
    use ug_mem::{ForkSource, GuestPhys, MemError, Memory, PAGE, Parent, Region, RunSet, pick};

    use super::Result;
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

    fn whole(memory: &dyn GuestPhys) -> std::result::Result<Vec<u8>, MemError> {
        let size = memory.size();
        let mut bytes = vec![0; size as usize];
        for (index, chunk) in bytes.chunks_mut(AT_ONCE as usize).enumerate() {
            match memory.read(index as u64 * AT_ONCE, chunk) {
                // The hole below 4 GiB of a large machine.
                Ok(()) | Err(MemError::OutOfRange { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(bytes)
    }

    fn measure(
        control: &Arc<ug_abi::Control>,
        region: &Region,
        parent: &Arc<Parent>,
    ) -> std::result::Result<Cost, MemError> {
        let source = RegionSource::open(control.clone(), region)?;
        let began = Instant::now();
        let view = Memory::new(ForkSource::new(source, parent.clone())?);
        let seen = whole(&view)?;
        view.refresh()?;
        let view_milliseconds = began.elapsed().as_secs_f64() * 1000.0;

        let direct = Memory::new(RegionSource::open(control.clone(), region)?);
        let began = Instant::now();
        let truth = whole(&direct)?;
        let direct_milliseconds = began.elapsed().as_secs_f64() * 1000.0;
        let own = RunSet::new(direct.written()?);

        let (mut changed, mut wrong) = (0, 0);
        let pages = seen.chunks(PAGE as usize).zip(truth.chunks(PAGE as usize));
        for (index, (a, b)) in pages.enumerate() {
            if a != b {
                if own.contains(index as u64 * PAGE) {
                    changed += 1;
                } else {
                    wrong += 1;
                }
            }
        }
        Ok(Cost {
            machine: region.machine().to_owned(),
            memory_bytes: region.size,
            own_bytes: own.bytes(),
            from_machine_bytes: view.source().fork_bytes(),
            view_milliseconds,
            direct_milliseconds,
            changed_pages: changed,
            wrong_pages: wrong,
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
        Ok(())
    }
}
