//! The unix socket. It is readable and writable by its owner only: who may
//! speak to the daemon learns what runs in every machine of the worker.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use crate::engine::Engine;
use crate::proto::{Code, MOST_WAIT_MS, Op, Reply, Request, Response, VERSION};

const MOST_CLIENTS: usize = 32;
/// A request is short; only answers are long.
const MOST_REQUEST: u64 = 64 << 10;

/// Binds the socket. A file a dead daemon left behind is taken over; one that
/// answers means a daemon is running, and anything else is not ours to remove.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    match fs::symlink_metadata(path) {
        Ok(there) if there.file_type().is_socket() => {
            if UnixStream::connect(path).is_ok() {
                let why = "another underglass daemon answers there";
                return Err(io::Error::new(io::ErrorKind::AddrInUse, why));
            }
            fs::remove_file(path)?;
        }
        Ok(_) => {
            let why = "there is a file there that is not a socket";
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, why));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Serves until the program ends, one thread a client.
pub fn serve(listener: UnixListener, engine: Arc<Engine>) {
    let clients = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                eprintln!("underglass: the socket: {error}");
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if clients.fetch_add(1, Ordering::AcqRel) >= MOST_CLIENTS {
            let busy = error(Code::Busy, "too many clients at once");
            // The client is turned away either way.
            let _ = write(&stream, &busy);
            clients.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let (engine, count) = (engine.clone(), clients.clone());
        let spawned = thread::Builder::new().name("client".into()).spawn(move || {
            if let Err(error) = talk(&engine, &stream)
                && !gone(&error)
            {
                eprintln!("underglass: a client: {error}");
            }
            count.fetch_sub(1, Ordering::AcqRel);
        });
        if let Err(error) = spawned {
            eprintln!("underglass: no thread for a client: {error}");
            clients.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// A client that left or fell silent is nothing to report.
fn gone(error: &io::Error) -> bool {
    use io::ErrorKind::{BrokenPipe, ConnectionReset, TimedOut, WouldBlock};
    matches!(
        error.kind(),
        BrokenPipe | ConnectionReset | TimedOut | WouldBlock
    )
}

fn error(code: Code, message: impl Into<String>) -> Reply {
    Reply::Error {
        code,
        message: message.into(),
    }
}

fn write(mut stream: &UnixStream, reply: &Reply) -> io::Result<()> {
    let mut line = serde_json::to_vec(&Response::of(reply)?)?;
    line.push(b'\n');
    stream.write_all(&line)
}

fn talk(engine: &Engine, stream: &UnixStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        (&mut reader)
            .take(MOST_REQUEST)
            .read_until(b'\n', &mut line)?;
        if line.is_empty() {
            return Ok(());
        }
        if line.last() != Some(&b'\n') {
            return write(
                stream,
                &error(Code::BadRequest, "a request line too long or cut"),
            );
        }
        write(stream, &answer(engine, &line))?;
    }
}

/// The request of one line, or why it is none.
pub fn request(line: &[u8]) -> Result<Op, Reply> {
    let value: serde_json::Value =
        serde_json::from_slice(line).map_err(|e| error(Code::BadRequest, e.to_string()))?;
    // Asked first: another version may shape everything else differently.
    if value.get("v").and_then(serde_json::Value::as_u64) != Some(u64::from(VERSION)) {
        let why = format!("this daemon speaks version {VERSION} of the protocol");
        return Err(error(Code::Version, why));
    }
    serde_json::from_value::<Request>(value)
        .map(|request| request.op)
        .map_err(|e| error(Code::BadRequest, e.to_string()))
}

fn answer(engine: &Engine, line: &[u8]) -> Reply {
    let op = match request(line) {
        Ok(op) => op,
        Err(reply) => return reply,
    };
    let wait = |ms: u64| Duration::from_millis(ms.min(MOST_WAIT_MS));
    match op {
        Op::Fleet => Reply::Fleet(Box::new(engine.fleet())),
        Op::Machine { machine } => match engine.machine(&machine) {
            Ok(detail) => Reply::Machine(Box::new(detail)),
            Err(why) => error(Code::NoSuchMachine, why),
        },
        Op::Scan { machine, wait_ms } => match engine.scan_now(machine.as_deref(), wait(wait_ms)) {
            Ok(details) => Reply::Scanned(details),
            Err(Some(why)) => error(Code::NoSuchMachine, why),
            Err(None) => error(Code::TimedOut, "the scan did not end in the time given"),
        },
        Op::Events { since, wait_ms } => {
            let (events, next, missed) = engine.events(since, wait(wait_ms));
            Reply::Events {
                events,
                next,
                missed,
            }
        }
        Op::Metrics => Reply::Metrics {
            text: engine.metrics(),
        },
    }
}
