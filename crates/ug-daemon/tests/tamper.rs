//! A rootkit's trick on a copy of a real machine's memory, seen by the daemon
//! with the real checks: told once, kept open, cleared when undone. Run with
//! `UG_DUMP=machine.mem cargo test -p ug-daemon --test tamper -- --ignored`.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ug_daemon::book::{Event, What};
use ug_daemon::config::Config;
use ug_daemon::engine::{Engine, Parts};
use ug_daemon::ledger::ClearedWhy;
use ug_daemon::source::Folder;
use ug_kernel::Kernel;
use ug_mem::{DumpSource, Memory};
use ug_objects::task::{self, TaskView};
use ug_session::Session;

/// The words that take a process out of the task list, as `list_del` does:
/// where in the file, what was there and what a rootkit puts there.
fn unlinking(dump: &Path) -> Vec<(u64, u64, u64)> {
    let session = Session::new(&[]).unwrap();
    let memory = Arc::new(Memory::new(DumpSource::open(dump).unwrap()));
    let kernel: Kernel = session.attach(memory).unwrap();
    let victim = task::processes(&kernel, TaskView::TaskList)
        .unwrap()
        .into_iter()
        .find(|p| p.command == "sleep")
        .expect("the machine sleeps");
    let tasks = kernel
        .profile()
        .types
        .field("task_struct", "tasks")
        .unwrap();
    let node = victim.address + u64::from(tasks.offset);
    let (next, prev) = (kernel.u64(node).unwrap(), kernel.u64(node + 8).unwrap());
    [(prev, node, next), (next + 8, node, prev)]
        .map(|(at, was, becomes)| (kernel.translate(at).unwrap(), was, becomes))
        .to_vec()
}

fn write(dump: &Path, words: impl Iterator<Item = (u64, u64)>) {
    let file = File::options().write(true).open(dump).unwrap();
    for (at, word) in words {
        file.write_all_at(&word.to_le_bytes(), at).unwrap();
    }
}

fn scan(engine: &Engine, since: &mut u64) -> Vec<Event> {
    engine.scan_now(None, Duration::from_secs(120)).unwrap();
    let (events, next, _) = engine.events(*since, Duration::ZERO);
    *since = next;
    events
}

#[test]
#[ignore = "needs a dump of a machine: set UG_DUMP"]
fn a_hidden_process_is_told_once_and_cleared_when_it_is_back() {
    let original = std::env::var("UG_DUMP").expect("UG_DUMP names a memory dump");
    let work = std::env::temp_dir().join(format!("ug-tamper-{}", std::process::id()));
    std::fs::create_dir_all(work.join("dumps")).unwrap();
    let dump = work.join("dumps/victim.mem");
    std::fs::copy(&original, &dump).unwrap();
    let words = unlinking(&dump);

    let mut config = Config::default();
    config.daemon.state = work.join("state.json");
    let engine = Engine::new(Parts {
        config,
        source: Box::new(Folder::new(work.join("dumps"))),
        session: Session::new(&[]).unwrap(),
        checks: ug_objects::checks(),
        book: Default::default(),
    });
    let threads = engine.start().unwrap();
    let mut since = 0;
    let found = |events: &[Event]| -> Vec<String> {
        events
            .iter()
            .filter_map(|e| match &e.what {
                What::Found { finding, .. } => Some(finding.finding.kind.clone()),
                _ => None,
            })
            .collect()
    };

    let clean = scan(&engine, &mut since);
    assert_eq!(found(&clean), Vec::<String>::new());
    assert!(engine.fleet().machines[0].last.as_ref().unwrap().complete);

    write(&dump, words.iter().map(|(at, _, hidden)| (*at, *hidden)));
    let hidden = scan(&engine, &mut since);
    assert_eq!(found(&hidden), ["hidden-process"]);
    assert_eq!(found(&scan(&engine, &mut since)), Vec::<String>::new());
    assert_eq!(engine.fleet().machines[0].findings, 1);

    write(&dump, words.iter().map(|(at, was, _)| (*at, *was)));
    assert_eq!(
        scan(&engine, &mut since),
        [],
        "one clean look is not enough"
    );
    let gone = scan(&engine, &mut since);
    assert!(matches!(
        gone.as_slice(),
        [Event {
            what: What::Cleared {
                why: ClearedWhy::NotSeen,
                ..
            },
            ..
        }]
    ));
    engine.stop(threads);
    std::fs::remove_dir_all(&work).unwrap();
}
