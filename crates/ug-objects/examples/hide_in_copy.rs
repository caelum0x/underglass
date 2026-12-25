//! Takes one process out of the kernel's records in a copy of a memory dump,
//! the way a rootkit does it inside a running machine: out of the task list and
//! out of the number `/proc` is listed from. The dump itself is not touched.
//!
//! ```sh
//! cargo run --release -p ug-objects --example hide_in_copy -- machine.mem hidden.mem 67
//! underglass hidden hidden.mem
//! ```

use std::error::Error;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::Path;

use ug_kernel::Kernel;
use ug_objects::task::{self, TaskView};
use ug_session::{Session, Target};

/// Writes a word at a kernel address of the copy.
fn poke(kernel: &Kernel, copy: &File, address: u64, word: u64) -> Result<(), Box<dyn Error>> {
    copy.write_all_at(&word.to_le_bytes(), kernel.translate(address)?)?;
    kernel.refresh()?;
    Ok(())
}

fn offset(kernel: &Kernel, structure: &str, field: &str) -> Result<u64, Box<dyn Error>> {
    let found = kernel.profile().types.field(structure, field);
    let found = found.ok_or_else(|| format!("the profile has no {structure}.{field}"))?;
    Ok(found.offset.into())
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [dump, copy, pid] = arguments.as_slice() else {
        return Err("usage: hide_in_copy DUMP COPY PID".into());
    };
    let pid: u32 = pid.parse()?;
    if Path::new(copy).exists() {
        return Err(format!("{copy} is there already, and is not written over").into());
    }
    fs::copy(dump, copy)?;
    let session = Session::new(&[])?;
    let kernel = session.kernel(&Target::parse(copy))?;
    let file = File::options().write(true).open(copy)?;

    let victim = task::processes(&kernel, TaskView::TaskList)?
        .into_iter()
        .find(|process| process.pid == pid)
        .ok_or("no process of that number is in the task list")?;
    // As `list_del` does: the neighbours point past it.
    let node = victim.address + offset(&kernel, "task_struct", "tasks")?;
    let (next, previous) = (kernel.u64(node)?, kernel.u64(node + 8)?);
    poke(&kernel, &file, previous, next)?;
    poke(&kernel, &file, next + 8, previous)?;
    // Its number leads nowhere.
    let number = kernel.u64(victim.address + offset(&kernel, "task_struct", "thread_pid")?)?;
    poke(&kernel, &file, number + offset(&kernel, "pid", "tasks")?, 0)?;

    println!(
        "{} (pid {pid}) is out of the task list and the PID index of {copy}",
        victim.command
    );
    Ok(())
}
