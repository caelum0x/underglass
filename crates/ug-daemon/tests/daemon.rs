//! The daemon on a folder of files: what it tells once, what it keeps over a
//! restart, and what a failed listing must not say. No kernel is in the files,
//! so every scan fails, which the daemon must say and not hide.

use std::sync::Arc;
use std::time::Duration;

use ug_daemon::book::{Book, Event, What};
use ug_daemon::config::Config;
use ug_daemon::engine::{Engine, Parts};
use ug_daemon::proto::{Op, Reply};
use ug_daemon::server::request;
use ug_daemon::source::{Folder, Seen};
use ug_daemon::state;
use ug_session::Session;

struct Folders(std::path::PathBuf);

impl Folders {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ug-{name}-{}", std::process::id()));
        std::fs::create_dir_all(path.join("dumps")).unwrap();
        Self(path)
    }

    fn engine(&self) -> Arc<Engine> {
        let mut config = Config::default();
        config.daemon.state = self.0.join("state.json");
        let (book, lost) = state::load(&config.daemon.state).unwrap();
        assert_eq!(lost, None);
        Engine::new(Parts {
            config,
            source: Box::new(Folder::new(self.0.join("dumps"))),
            session: Session::new(&[]).unwrap(),
            checks: Vec::new(),
            book,
        })
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn events(engine: &Engine, since: u64) -> Vec<Event> {
    engine.events(since, Duration::ZERO).0
}

#[test]
fn a_restart_tells_nothing_twice_and_a_machine_that_cannot_be_read_is_said_so() {
    let folders = Folders::new("restart");
    std::fs::write(folders.0.join("dumps/one.mem"), vec![0; 1 << 20]).unwrap();

    let engine = folders.engine();
    let threads = engine.start().unwrap();
    let scanned = engine.scan_now(None, Duration::from_secs(20)).unwrap();
    engine.stop(threads);
    let told = events(&engine, 0);
    assert!(matches!(told[0].what, What::Came { .. }));
    assert!(
        told.iter()
            .any(|e| matches!(e.what, What::ScanFailed { .. }))
    );
    assert!(!scanned[0].row.last.as_ref().unwrap().complete);

    let engine = folders.engine();
    let threads = engine.start().unwrap();
    engine.scan_now(None, Duration::from_secs(20)).unwrap();
    engine.stop(threads);
    let last = told.last().unwrap().seq;
    assert_eq!(events(&engine, last), Vec::new(), "nothing is new");

    std::fs::remove_file(folders.0.join("dumps/one.mem")).unwrap();
    engine.tick();
    assert!(matches!(
        events(&engine, last).last().unwrap().what,
        What::Went
    ));
    assert!(engine.fleet().machines.is_empty());

    // The folder gone is a listing that fails, not a fleet that left.
    std::fs::remove_dir(folders.0.join("dumps")).unwrap();
    let before = engine.fleet().next_seq;
    engine.tick();
    assert!(engine.fleet().list_error.is_some());
    assert_eq!(engine.fleet().next_seq, before);
}

#[test]
fn a_capture_is_told_and_another_version_is_refused() {
    let seen = |own: &str| {
        vec![Seen {
            key: "virtax-m".into(),
            machine: "m".into(),
            own: own.into(),
            size: 1 << 30,
            written_pages: 0,
        }]
    };
    let mut book = Book::default();
    book.observe(&seen("m.a"), 1, true, 60);
    book.observe(&seen("m.b"), 2, true, 60);
    assert!(matches!(book.events.back().unwrap().what, What::Captured));
    assert_eq!(
        book.machines["virtax-m"].born_ns,
        Some(0xa),
        "the first layer stays"
    );

    assert_eq!(request(br#"{"v":1,"op":"fleet"}"#).ok(), Some(Op::Fleet));
    let refused = request(br#"{"v":2,"op":"fleet"}"#);
    assert!(matches!(refused, Err(Reply::Error { .. })));
}
