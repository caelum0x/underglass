//! Every reader of the program, run on one memory.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ug_kernel::Kernel;
use ug_mem::GuestPhys;
use ug_objects::{ModuleView, TaskView, bpf, detail, module, task, wait};
use ug_profile::Profile;

pub struct Ran {
    pub name: &'static str,
    pub took: Duration,
    pub panicked: bool,
    pub answered: bool,
}

/// The runs so far, and what to do after each one.
struct Log<'a> {
    ran: Vec<Ran>,
    after: &'a mut dyn FnMut(),
}

fn run<T, E>(
    name: &'static str,
    log: &mut Log<'_>,
    read: impl FnOnce() -> Result<T, E>,
) -> Option<T> {
    let from = Instant::now();
    let result = catch_unwind(AssertUnwindSafe(read));
    let panicked = result.is_err();
    let value = result.ok().and_then(Result::ok);
    log.ran.push(Ran {
        name,
        took: from.elapsed(),
        panicked,
        answered: value.is_some(),
    });
    (log.after)();
    value
}

pub fn all(memory: Arc<dyn GuestPhys>, profile: Arc<Profile>, after: &mut dyn FnMut()) -> Vec<Ran> {
    let mut log = Log {
        ran: Vec::new(),
        after,
    };
    let ran = &mut log;
    let Some(kernel) = run("locate", ran, || Kernel::locate(memory, profile)) else {
        return log.ran;
    };
    let k = &kernel;
    run("info", ran, || ug_kernel::identity(k));
    run("log", ran, || ug_kernel::read_log(k));
    run("console", ran, || ug_kernel::read_console(k));
    for view in TaskView::ALL {
        run(view.name(), ran, || task::tasks(k, view));
    }
    for view in ModuleView::ALL {
        run(view.name(), ran, || module::modules(k, view));
    }
    for check in ug_objects::checks() {
        let name = match check.name() {
            "hidden-process" => "check hidden-process",
            "hidden-module" => "check hidden-module",
            _ => "check unowned-code",
        };
        run(name, ran, || ug_kernel::confirmed(k, check.as_ref()));
    }
    run("bpf", ran, || bpf::programs(k));
    run("explain", ran, || wait::explain(k, false));
    run("disks", ran, || wait::disks(k));
    let first = run("tasks", ran, || task::tasks(k, TaskView::TaskList));
    let user = first
        .into_iter()
        .flatten()
        .filter(|t| !t.process.kernel_thread);
    for t in user.take(3) {
        let at = t.process.address;
        run("detail", ran, || detail::detail(k, at));
        run("open files", ran, || detail::open_files(k, at));
        run("mappings", ran, || detail::mappings(k, at));
    }
    log.ran
}
