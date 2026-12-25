# How it reads memory

![how it reads](pictures/how.png)

## The bytes

virtax's host module keeps every machine's memory and can say, through `/dev/virtax-control`:

| Request | Answer | Used for |
|---|---|---|
| `regions` | every machine's memory: its name, size and own layer | which machines there are |
| `holds` | which pages one layer holds itself | what a machine wrote |
| `read` | bytes of a region, as the machine would see them | everything else |

`crates/ug-abi` declares the three; their layouts are virtax's `worker/kernel/zig/abi.zig`, taken
under its MIT choice. Guest physical address and region offset are the same up to 3 GiB; what does
not fit below continues at 4 GiB (`crates/ug-mem/src/map.rs`; unit tested, not yet run live).

Pages a fork never wrote are the same for all forks of one point, so they can be read once and
served to each (`crates/ug-mem/src/fork.rs`; used by `cost`, not yet by the daemon). A page is
shared only after the fork's own layer was asked again and still does not hold it.

## The kernel

A guest's kernel is loaded at a random place and runs at another random address
(`crates/ug-kernel/src/locate.rs`):

1. The physical base is a multiple of 2 MiB and the version banner stands at a fixed distance from
   it, so there are about a thousand places to look in a 2 GiB machine, not 2 GiB to search.
2. The address of the kernel's top page table, as the running kernel holds it, gives the virtual
   slide.
3. The table must lead back to where the kernel was found, for its start, its banner and its first
   task, and that task must be called `swapper`. Else the machine is refused.

From there every address is translated through the machine's own page tables (4 or 5 levels).

## The shapes

Symbols and structure layouts come from a profile of one exact kernel, made outside any machine
(`profile/make.sh`): symbols from the kernel image virtax publishes, checked against the hash virtax
pins; layouts as BTF from the same source and configuration. virtax's kernel carries no BTF of its
own, and nothing is read from inside a guest to learn them.

## What is walked

| What | Where it is read from |
|---|---|
| Processes | the task list; the PID index; every `task_struct` the allocator gave out, found through the page array; each processor's run queue |
| Modules | the module list; `module_kset`; the module address tree; executable pages of the module area |
| Executable memory | owners claimed by modules, BPF programs and kernel probes |
| BPF programs | the program IDR |
| Files, sockets, maps | each process's descriptor table and memory areas |
| Kernel stacks | unwound by the kernel's own ORC tables; checked against `/proc/<pid>/stack` |
| Disk waits | the requests each block device has not answered, and the tasks that sleep on them |
| Log | the `printk` ring, as the kernel's own readers read it |
| Console | the serial port's transmit ring: the last 4 KiB programs wrote |

## A machine that moves

No read of a running machine is one instant's picture.

- Every walk is bounded in length and refuses to go in circles. A pointer that leads nowhere is an
  error with its address.
- A walk that fails like that is tried again on a fresh look, four times at most.
- A finding counts only when a second look, 50 ms later, shows it again.
- The daemon calls a finding gone only after two scans that could have seen it did not.
