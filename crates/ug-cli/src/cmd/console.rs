use ug_session::{Session, Target};

use super::Result;
use crate::output;

pub fn run(session: &Session, target: &str, json: bool) -> Result {
    let kernel = session.kernel(&Target::parse(target))?;
    let console = ug_kernel::read_console(&kernel)?;
    if json {
        return output::json(&console);
    }
    if console.ports.is_empty() {
        eprintln!("underglass: no program holds a serial console open in this machine");
    }
    for port in &console.ports {
        if port.text.is_empty() {
            continue;
        }
        eprintln!("== {} ({} bytes written)", port.name, port.written);
        output::line(output::printable(&port.text).trim_end())?;
    }
    Ok(())
}
