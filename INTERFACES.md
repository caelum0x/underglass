# Who owns what

The core is built and belongs to nobody of the three: change it only for a fault, in a commit of its own.

| Path | Holds | Owner |
|---|---|---|
| `crates/ug-abi` | the ioctls `regions`, `holds`, `read` | core |
| `crates/ug-mem` | `GuestPhys`, live region, fork over parent, dump, cache, byte counts | core |
| `crates/ug-profile`, `profile/`, `profiles/` | symbols and structure layouts of the pinned kernel | core |
| `crates/ug-kernel` | KASLR, page tables, `Object`, lists, xarray, per-CPU, log, console, `Finding`, `Check` | core |
| `crates/ug-session`, `crates/ug-cli`, `crates/ug-daemon` (new), `packaging/` | opening targets, daemon, fleet, output, commands | **A** |
| `crates/ug-objects` (new) | processes, modules, hidden things | **B** |
| `crates/ug-integrity`, `crates/ug-tree` (new), `proof/hide/` | code, tables, secrets, tree, diff, the hidden module | **C** |

The workspace takes every `crates/*`: a new crate needs no edit outside itself. Declare your dependencies
in your own `Cargo.toml`.

## What you build on

```rust
let session = ug_session::Session::new(&profile_files)?;
let kernel  = session.kernel(&ug_session::Target::parse("mch_…" /* or a dump file */))?;

kernel.symbol("init_task")?;                    // running address; symbol_at(), is_text()
kernel.global("init_task", "task_struct")?      // Object: number, signed, text, bytes,
      .member("tasks")?;                        //   member, follow, element, at
kernel.list(head, "task_struct", "tasks")?;     // hash_list, xarray(address), idr(address)
kernel.per_cpu(kernel.symbol("runqueues")?, 0)?; // processors()
kernel.translate_in(user_table_gpa, address)?;  // another address space
kernel.memory().written()?;                     // the runs the machine itself wrote
```

`ug_mem::ForkSource::new(source, parent)` reads a fork through what its siblings share.
`ug_kernel::confirmed(&kernel, &check)` reports only what a second, fresh look shows again.

## What you give

```rust
// B, crates/ug-objects. Process and Module are in ug_kernel.
pub enum TaskView { TaskList, PidIndex, Slabs, RunQueues }
pub enum ModuleView { List, Kset, ExecutableAreas }
pub fn processes(k: &Kernel, view: TaskView) -> Result<Vec<Process>, KernelError>;
pub fn modules(k: &Kernel, view: ModuleView) -> Result<Vec<Module>, KernelError>;
pub fn checks() -> Vec<Box<dyn Check>>;          // HiddenProcess, HiddenModule, UnownedCode

// C, crates/ug-integrity and crates/ug-tree. A Baseline is made from a clean machine.
pub fn checks(baseline: Arc<Baseline>) -> Vec<Box<dyn Check>>; // PatchedCode, HookedTable, Secret
pub fn build(memory: &dyn GuestPhys, parent: Option<&Tree>) -> Result<Tree, MemError>; // root(), changed()
```

## Commands

`underglass NAME …` runs the program `underglass-NAME` beside it, and passes `--profile FILE` and `--json`
on. B and C ship theirs in their own crate (`src/bin/underglass-ps.rs`), so nobody waits for anybody's
build. A owns `list`, `log`, `console`, `info`, `dump`, `cost`, `profile` and the daemon, which calls the
`checks()` of B and C once they exist. Whatever a guest wrote goes through `printable` before a terminal
(`crates/ug-cli/src/output.rs`).

## Proof and runs

`proof/core.sh` and `.github/workflows/live.yml` are the core's. Add your own `proof/<name>.sh` and workflow,
on your own branch, `timeout-minutes: 20`, after `bash host/up.sh`. The live run keeps a dump of a real
machine as the artifact `dump`: `gh run download <run> -n dump`, `zstd -d --sparse machine.mem.zst`, then
every command reads `machine.mem` on any system.

A structure the profile lacks: append its header in `profile/types.sh`, push to `core`, and take the new
profile from the `profile` run. Offsets come from there and nowhere else.
