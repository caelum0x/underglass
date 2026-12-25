//! A real machine's memory, tampered with the way a rootkit would: a process
//! and a module take themselves out of the kernel's records, in a copy of a
//! dump. Run with `UG_DUMP=machine.mem cargo test -p ug-objects -- --ignored`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ug_kernel::{Check, Finding, Kernel};
use ug_mem::{DumpSource, MemError, Memory, PageSource, Run};
use ug_objects::module::{HiddenModule, ModuleView, UnownedCode};
use ug_objects::task::{self, HiddenProcess, TaskView};
use ug_session::Session;

/// The dump as it is, with the bytes written over it on top.
#[derive(Clone)]
struct Tampered {
    dump: Arc<DumpSource>,
    written: Arc<Mutex<BTreeMap<u64, u8>>>,
}

impl PageSource for Tampered {
    fn size(&self) -> u64 {
        self.dump.size()
    }
    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        self.dump.fetch(gpa, into)?;
        let written = self.written.lock().unwrap();
        for (at, byte) in written.range(gpa..gpa + into.len() as u64) {
            into[(at - gpa) as usize] = *byte;
        }
        Ok(())
    }
    fn written(&self) -> Result<Vec<Run>, MemError> {
        self.dump.written()
    }
}

/// Writes a word at a kernel virtual address.
fn poke(kernel: &Kernel, tampered: &Tampered, address: u64, word: u64) {
    let physical = kernel.translate(address).unwrap();
    let mut written = tampered.written.lock().unwrap();
    for (index, byte) in word.to_le_bytes().into_iter().enumerate() {
        written.insert(physical + index as u64, byte);
    }
    drop(written);
    kernel.refresh().unwrap();
}

/// Takes the entry at `node` out of its doubly linked list, as `list_del` does.
fn unlink(kernel: &Kernel, tampered: &Tampered, node: u64) {
    let (next, prev) = (kernel.u64(node).unwrap(), kernel.u64(node + 8).unwrap());
    poke(kernel, tampered, prev, next);
    poke(kernel, tampered, next + 8, prev);
}

fn offset(kernel: &Kernel, structure: &str, field: &str) -> u64 {
    kernel
        .profile()
        .types
        .field(structure, field)
        .unwrap()
        .offset
        .into()
}

fn found(kernel: &Kernel, check: &dyn Check) -> Vec<Finding> {
    ug_kernel::confirmed(kernel, check).unwrap()
}

#[test]
#[ignore = "needs a dump of a machine: set UG_DUMP"]
fn what_takes_itself_out_of_the_records_is_still_found() {
    let path = std::env::var("UG_DUMP").expect("UG_DUMP names a memory dump");
    let tampered = Tampered {
        dump: Arc::new(DumpSource::open(Path::new(&path)).unwrap()),
        written: Arc::default(),
    };
    let session = Session::new(&[]).unwrap();
    let kernel = session
        .attach(Arc::new(Memory::new(tampered.clone())))
        .unwrap();
    for check in ug_objects::checks() {
        assert_eq!(
            found(&kernel, check.as_ref()),
            [],
            "a clean machine: {}",
            check.name()
        );
    }

    let victim = task::processes(&kernel, TaskView::TaskList)
        .unwrap()
        .into_iter()
        .find(|p| p.command == "sleep")
        .expect("the machine sleeps");
    unlink(
        &kernel,
        &tampered,
        victim.address + offset(&kernel, "task_struct", "tasks"),
    );
    let hidden = found(&kernel, &HiddenProcess);
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(hidden[0].pid, Some(victim.pid));
    assert_eq!(hidden[0].missing_from, ["task-list"]);

    // And out of the index `/proc` is listed from: its number leads nowhere.
    let number = kernel
        .u64(victim.address + offset(&kernel, "task_struct", "thread_pid"))
        .unwrap();
    poke(
        &kernel,
        &tampered,
        number + offset(&kernel, "pid", "tasks"),
        0,
    );
    let hidden = found(&kernel, &HiddenProcess);
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(hidden[0].missing_from, ["task-list", "pid-index"]);
    assert!(
        hidden[0].seen_in.contains(&"slabs".to_owned()),
        "{hidden:?}"
    );

    let module = ug_objects::modules(&kernel, ModuleView::List).unwrap()[0].clone();
    unlink(
        &kernel,
        &tampered,
        module.address + offset(&kernel, "module", "list"),
    );
    let object = module.address + offset(&kernel, "module", "mkobj");
    let entry =
        object + offset(&kernel, "module_kobject", "kobj") + offset(&kernel, "kobject", "entry");
    unlink(&kernel, &tampered, entry);
    let hidden = found(&kernel, &HiddenModule);
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(hidden[0].missing_from, ["module-list", "kset"]);

    // Gone from the address tree as well: only its executable pages remain.
    let memory = module.address + offset(&kernel, "module", "mem");
    let step = u64::from(kernel.profile().types.size_of("module_memory").unwrap());
    let holder = offset(&kernel, "module_memory", "mtn") + offset(&kernel, "mod_tree_node", "mod");
    for kind in 0..7 {
        poke(&kernel, &tampered, memory + kind * step + holder, 0);
    }
    let hidden = found(&kernel, &HiddenModule);
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert!(hidden[0].subject.starts_with(&module.name), "{hidden:?}");
    assert_eq!(hidden[0].seen_in, ["executable-areas"]);
    assert_eq!(found(&kernel, &UnownedCode), []);

    // With its description wiped too, the code is still there and nobody's.
    poke(
        &kernel,
        &tampered,
        module.address + offset(&kernel, "module", "name"),
        0,
    );
    assert_eq!(found(&kernel, &HiddenModule), []);
    let unowned = found(&kernel, &UnownedCode);
    assert!(!unowned.is_empty());
    assert!(
        unowned
            .iter()
            .all(|f| (module.text..module.text + module.text_size).contains(&f.address.unwrap()))
    );
}
