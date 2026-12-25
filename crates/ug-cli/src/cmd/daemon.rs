//! `underglass daemon`: opens what it needs, locks itself in and works until it
//! is told to stop.

use std::sync::Arc;
use std::thread;

use ug_daemon::config::{Config, SourceKind};
use ug_daemon::engine::{Engine, Parts};
use ug_daemon::source::{Folder, Source};
use ug_daemon::{sandbox, server, state};
use ug_session::Session;

use super::{Context, Exit, Result};
use crate::checks;

pub fn source(config: &Config) -> std::result::Result<Box<dyn Source>, String> {
    match (config.source.kind, &config.source.directory) {
        (SourceKind::Dumps, Some(folder)) => Ok(Box::new(Folder::new(folder.clone()))),
        (SourceKind::Dumps, None) => Err("source.directory is needed for dumps".into()),
        #[cfg(target_os = "linux")]
        (SourceKind::Virtax, _) => Ok(Box::new(ug_daemon::source::Worker::open(
            &config.source.device,
        )?)),
        #[cfg(not(target_os = "linux"))]
        (SourceKind::Virtax, _) => Err(
            "running machines need Linux with the virtax host module; set source.kind = \"dumps\""
                .into(),
        ),
    }
}

/// The signals that end the daemon, held back from every thread so that one
/// place can wait for them.
fn hold_signals() -> std::io::Result<libc::sigset_t> {
    // SAFETY: the set is filled before it is used.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut set, signal);
        }
        match libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) {
            0 => Ok(set),
            error => Err(std::io::Error::from_raw_os_error(error)),
        }
    }
}

fn wait_for(set: &libc::sigset_t) -> std::io::Result<i32> {
    let mut signal = 0;
    // SAFETY: both point to live values.
    match unsafe { libc::sigwait(set, &mut signal) } {
        0 => Ok(signal),
        error => Err(std::io::Error::from_raw_os_error(error)),
    }
}

pub fn run(context: &Context<'_>) -> Result {
    let config = context.settings()?;
    let mut profiles = context.profiles.to_vec();
    profiles.extend(config.profiles.iter().cloned());
    // Everything is opened first: after the lock-down nothing new can be.
    let session = Session::new(&profiles)?;
    let source = source(&config)?;
    let socket = config.daemon.socket.clone();
    let listener = server::bind(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    if let Some(folder) = config.daemon.state.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let (book, lost) = state::load(&config.daemon.state)
        .map_err(|e| format!("{}: {e}", config.daemon.state.display()))?;
    if let Some(lost) = lost {
        eprintln!("underglass: {lost}");
    }
    let signals = hold_signals()?;
    let locked = if config.daemon.sandbox {
        sandbox::lock_down()?
    } else {
        "none: turned off in the configuration".into()
    };
    eprintln!(
        "underglass: {}, socket {}, sandbox {locked}",
        source.describe(),
        socket.display()
    );
    let names = checks::names();
    if names.is_empty() {
        eprintln!(
            "underglass: no detection check is part of this program: machines are followed and their logs read, nothing else is checked"
        );
    }

    let engine = Engine::new(Parts {
        config,
        source,
        session,
        checks: checks::all(),
        book,
    });
    engine.set_sandbox(locked);
    let threads = engine.start()?;
    let served = Arc::clone(&engine);
    thread::Builder::new()
        .name("socket".into())
        .spawn(move || server::serve(listener, served))?;

    let signal = wait_for(&signals)?;
    eprintln!("underglass: signal {signal}, stopping");
    engine.stop(threads);
    if let Err(error) = std::fs::remove_file(&socket) {
        eprintln!("underglass: {}: {error}", socket.display());
    }
    Ok(Exit::Clean)
}
