//! What programs last wrote to the serial console.
//!
//! A write to `/dev/console` goes into the serial port's transmit ring, one
//! page, and stays there after it was sent until newer bytes cover it. So the
//! last 4 KiB a program said can be read back, also from a machine that no
//! longer answers. The kernel's own messages go to the port directly and are
//! in the log, not here.

use serde::Serialize;

use crate::error::KernelError;
use crate::kernel::Kernel;
use crate::object::Object;

/// Ports looked at: virtax's guests have their console on the first.
const PORTS: u64 = 4;

#[derive(Debug, Clone, Serialize)]
pub struct Port {
    pub name: String,
    /// Bytes written to the port since it was last opened or flushed.
    pub written: u64,
    /// The text still in the ring, oldest first.
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Console {
    /// The ports a program holds open.
    pub ports: Vec<Port>,
}

/// The ring from the next byte to be written round to the last one written.
fn unroll(ring: &[u8], written: u64) -> String {
    if ring.is_empty() {
        return String::new();
    }
    let at = (written % ring.len() as u64) as usize;
    let bytes: Vec<u8> = ring[at..]
        .iter()
        .chain(&ring[..at])
        .copied()
        // A page never written is zeros; a terminal's line ends carry `\r`.
        .filter(|b| *b != 0 && *b != b'\r')
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn port(kernel: &Kernel, state: Object<'_>, line: u64) -> Result<Option<Port>, KernelError> {
    let tty = state.member("port")?;
    let buffer = tty.number("xmit_buf")?;
    if buffer == 0 {
        return Ok(None);
    }
    let fifo = tty.member("xmit_fifo")?.member("kfifo")?;
    let size = fifo.number("mask")? + 1;
    if !size.is_power_of_two() || size > 1 << 16 {
        return Err(KernelError::Corrupt {
            what: "a serial transmit ring",
            address: buffer,
            why: format!("{size} bytes"),
        });
    }
    let written = fifo.number("in")?;
    let ring = kernel.bytes(buffer, size as usize)?;
    Ok(Some(Port {
        name: format!("ttyS{line}"),
        written,
        text: unroll(&ring, written),
    }))
}

pub fn read_console(kernel: &Kernel) -> Result<Console, KernelError> {
    let driver = kernel.global("serial8250_reg", "uart_driver")?;
    let states = driver.number("state")?;
    let mut console = Console::default();
    if states == 0 {
        return Ok(console);
    }
    let size = u64::from(kernel.object("uart_state", states)?.size());
    for line in 0..driver.number("nr")?.min(PORTS) {
        let state = kernel.object("uart_state", states + line * size)?;
        console.ports.extend(port(kernel, state, line)?);
    }
    Ok(console)
}

#[cfg(test)]
mod tests {
    use super::unroll;

    #[test]
    fn the_ring_is_read_from_its_oldest_byte() {
        assert_eq!(unroll(b"worlhello ", 14), "hello worl");
        assert_eq!(unroll(b"ab\r\n\0\0\0\0", 4), "ab\n");
    }
}
