//! `underglass list`: what runs on this worker, seen from the host module and
//! from each machine's own kernel.

use super::Result;
#[cfg(not(target_os = "linux"))]
use ug_session::Session;

#[cfg(not(target_os = "linux"))]
pub fn run(_: &Session, _: bool) -> Result {
    Err("listing machines needs a virtax worker (Linux); dumps work anywhere".into())
}

#[cfg(target_os = "linux")]
pub use linux::run;

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Arc;

    use serde::Serialize;
    use ug_kernel::Identity;
    use ug_mem::virtax::{RegionSource, regions};
    use ug_mem::{Memory, PAGE, Region};
    use ug_session::Session;

    use super::Result;
    use crate::cmd::Exit;
    use crate::output;

    #[derive(Serialize)]
    struct Machine {
        machine: String,
        #[serde(flatten)]
        region: Region,
        /// Absent where no profile fits, with the reason in `unknown`.
        identity: Option<Identity>,
        unknown: Option<String>,
    }

    fn look(session: &Session, source: RegionSource) -> std::result::Result<Identity, String> {
        let kernel = session
            .attach(Arc::new(Memory::new(source)))
            .map_err(|e| e.to_string())?;
        ug_kernel::identity(&kernel).map_err(|e| e.to_string())
    }

    pub fn run(session: &Session, json: bool) -> Result {
        let control = Arc::new(ug_abi::Control::open()?);
        let machines: Vec<Machine> = regions(&control)?
            .into_iter()
            .map(|region| {
                let seen = RegionSource::open(control.clone(), &region)
                    .map_err(|e| e.to_string())
                    .and_then(|source| look(session, source));
                Machine {
                    machine: region.machine().to_owned(),
                    identity: seen.as_ref().ok().cloned(),
                    unknown: seen.err(),
                    region,
                }
            })
            .collect();
        let exit = if machines.iter().any(|m| m.unknown.is_some()) {
            Exit::Incomplete
        } else {
            Exit::Clean
        };
        if json {
            output::json(&machines)?;
            return Ok(exit);
        }
        if machines.is_empty() {
            return output::line("no machine runs on this worker");
        }
        let rows: Vec<Vec<String>> = machines
            .iter()
            .map(|m| {
                let identity = m.identity.as_ref();
                let shown =
                    |value: Option<String>| output::printable(&value.unwrap_or_else(|| "?".into()));
                vec![
                    m.machine.clone(),
                    shown(identity.map(|i| i.hostname.clone())),
                    output::bytes(m.region.size),
                    output::bytes(m.region.held_pages * PAGE),
                    output::bytes(m.region.away_pages * PAGE),
                    shown(identity.map(|i| i.release.clone())),
                    shown(identity.map(|i| i.processors.to_string())),
                    shown(identity.and_then(|i| i.uptime_seconds.map(|s| format!("{s} s")))),
                ]
            })
            .collect();
        output::table(
            &[
                "MACHINE", "HOSTNAME", "MEMORY", "OWN", "AWAY", "KERNEL", "CPUS", "UPTIME",
            ],
            &rows,
        )?;
        for m in machines.iter().filter(|m| m.unknown.is_some()) {
            let why = m.unknown.as_deref().unwrap_or_default();
            eprintln!("underglass: {}: {}", m.machine, output::printable(why));
        }
        Ok(exit)
    }
}
