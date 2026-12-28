# Underglass: a virtax machine says nothing. See why.

Reads a running [virtax](https://virtax.dev) machine from its host, with nothing installed inside it.

```sh
sudo underglass explain mch_…
```

![A virtax machine that answers no command, and what Underglass says of it](docs/pictures/opening.png)

A real virtax worker: the machine never came up because virtax held back its disk writes
([run 52118395996](https://github.com/caelum0x/underglass/actions/runs/52118395996), [the text](media/recordings/opening.txt)).

[The film, under 3 min](media/underglass.mp4) · [Start in five minutes](docs/start.md) ·
[Commands](docs/commands/README.md) · [How it reads](docs/how-it-reads.md) ·
[Threat model](docs/threat-model.md) · [For operators](docs/operators.md)

## It started with a silent machine

On 25 December a machine here answered no command for forty seconds, and `vx machine logs` refused:
`phase: stopped`. Its memory was still on the host. A short script read 128 MB of it in 0.084 s and
found the last line its start program had written.

![25 December, 02:59 UTC](docs/pictures/silent.png)

The reason was one line in the host's journal: virtax holds a machine's writes while its host is low
on room. Underglass is that script made into a tool. Here it is on a machine made to hang the same
way, on purpose:

![underglass explain](docs/pictures/explain.png)

## Whose memory is it

virtax charges a fork for the pages it has written and can say which pages those are. Underglass
says what they hold.

```sh
sudo underglass memory mch_…            # what this fork wrote since it started, by owner
sudo underglass odd --all               # the one machine that is not like the others
sudo underglass diff before.mem mch_…   # what happened in between
sudo underglass addr mch_… 0xffff…      # what stands there
sudo underglass crash mch_…             # why its kernel died, and who held the memory
```

It reads the guest kernel's page array, walks every process's page tables and the kernel's own, and
follows each cached page to its file, so that every frame has one owner: a process's heap, a file by
its path, a kernel cache by name, a stack, a module, free.

![every page of a machine](docs/pictures/memory.png)

The pictures below are of guests of virtax's published kernel (release 0.1.25, the same image as
0.1.23) booted under QEMU, their memory saved from outside; those of one machine's memory and of one
address are of a real virtax 0.1.23 machine.
[`proof/account.sh`](proof/account.sh) checks the same five commands on forks of a real virtax host;
**it has not been run yet**.

![what happened between two states](docs/pictures/between.png)

![the machine that differs](docs/pictures/odd.png)

![an address](docs/pictures/address.png)

![out of memory](docs/pictures/starved.png)

## A whole worker, followed

One daemon lists every machine of the worker, knows forks from other boots, scans what is new or has
written much, and says each thing once.

![underglass top](docs/pictures/fleet.png)

## Start

On a virtax worker, with Rust 1.89 or newer:

```sh
cargo build --release && sudo target/release/underglass install
```

Then `sudo underglass top`, `sudo underglass watch`, `sudo underglass explain mch_…`.

## What it finds

| | Command | Shown |
|---|---|---|
| Why a machine waits: blocked tasks, their kernel stacks, unanswered disk requests | `explain` | live |
| Kernel log and serial console of a machine that answers nothing | `log`, `console` | live |
| Processes, open files, sockets, mapped memory, kernel stacks | `ps`, `proc` | live, equal to the machine's own `/proc` |
| Loaded modules and BPF programs, and executable memory nobody owns | `lsmod`, `bpf` | live, no false alarm |
| Out of memory and a tainted kernel, as the guest's kernel reports them | `watch` | live |
| A panicked kernel: why it panicked, and its log | `explain`, `log` | live ([run 52118327601](https://github.com/caelum0x/underglass/actions/runs/52118327601)) |
| A machine that restarted after a panic: the new kernel is read, not the dead one | `explain`, `info` | live (same run) |
| Panic, oops, lockup, hung task and warning records raised as findings | `watch` | recognised; not yet seen on a live machine |
| Whose every page is; what a fork wrote, by owner | `memory` | on a real machine's memory; a fork's own pages not yet on a host |
| What happened between two states | `diff` | on a QEMU guest of virtax's kernel |
| The one machine of a fleet that differs | `odd` | on QEMU guests and on three real machines' memory |
| What stands at an address, down to a structure's field | `addr` | on a real machine's memory |
| Why a kernel died and who held the memory | `crash` | on QEMU guests of virtax's kernel (no-init, sysrq, out of memory) |
| A process missing from the task list or PID index | `hidden`, `scan` | **on a changed copy of a real machine's memory** |
| A module missing from its lists | `hidden`, `scan` | **on a changed copy of a real machine's memory** |

"Live" means a proof script checked it on a real virtax machine; [FEATURES.md](FEATURES.md) has
every row, the unbuilt ones included.

![a hidden process](docs/pictures/hidden.png)

## How it works

![how it reads](docs/pictures/how.png)

virtax's host module already knows every machine's memory. Underglass asks it three read-only
things, finds each guest's kernel despite address randomisation, walks the guest's own page tables
and reads kernel structures whose layouts come from a profile of the pinned kernel, made outside any
machine. Something hidden is something one view holds and another does not.
[More](docs/how-it-reads.md).

## A panic, both ways

virtax starts its guest kernel with `panic=-1`: a panicked machine restarts at once, in the same
memory. The dead kernel stays readable there for a moment, beside the new one. Underglass finds
every kernel in the memory and reads the one that runs. A machine that sets `kernel.panic=0` stays
down, and is read where it stopped.

![a machine that stays down](docs/pictures/panic.png)

![a machine that restarts](docs/pictures/restart.png)

## Measured

One worker on a GitHub runner (ubuntu-26.04 with KVM), virtax 0.1.23, on 27 December 2026.
Each row links the run it comes from.

| What | Number | Run |
|---|---|---|
| Machines in one pass, memory in all | 12, 23 GiB | [52118333258](https://github.com/caelum0x/underglass/actions/runs/52118333258) |
| Read by that pass | 486 MiB | same |
| Slowest machine; whole pass asked and answered | 38 ms; 232 ms | same |
| Daemon resident memory afterwards | 157,916 KiB | same |
| Findings on clean machines | 0 | same |
| Scans: complete, incomplete, failed while a machine was still booting | 47, 0, 2 | same |
| Processes and kernel stacks equal to the guest's `/proc` | 7 of 7 | [52118395996](https://github.com/caelum0x/underglass/actions/runs/52118395996) |
| Quiet scans while 4,771 processes started | 10 of 10 | same |
| A panic read from outside; after a restart, uptime inside and outside | 17 s and 17 s | [52118327601](https://github.com/caelum0x/underglass/actions/runs/52118327601) |
| Log and console of a stopped machine; dumps; forks | proven | [52118329718](https://github.com/caelum0x/underglass/actions/runs/52118329718) |
| Pages a fork of a 2 GiB machine holds of its own, after 10 s and 60 s (virtax of 25 December) | 988 and 1,116 (3.9 and 4.4 MiB) | [51728211899](https://github.com/caelum0x/underglass/actions/runs/51728211899) |
| A running machine's own pages, read by the first test script (same) | 130 MB in 0.071 s | same |

The daemon can only read: it holds no capability, and seccomp refuses every other ioctl, sockets and
new programs (`sudo underglass sandbox` tries each).

## Damaged memory

`ug-damage` makes 2,400 damaged copies of a real machine's memory and of the profile (bits flipped,
pages wiped, huge lengths, crossed and circular pointers, memory cut short, broken profile files)
and runs every reader on each. It fails a case for a panic, a reader over 1 s or a heap over 1 GB.

```sh
cargo run --release -p ug-damage -- machine.mem
```

On 27 December: 2,400 cases on the memory of a real virtax 0.1.23 machine, none failed; the slowest
reader took 0.34 s and the heap stayed under 239 MB. The first runs found a panic on a lying profile,
walks that did not end or took over a second, and a profile file that unpacked without limit. They are
fixed, with [tests](crates/ug-damage/tests/hostile.rs). This is one seed of random damage, not a
hostile guest.

## What it cannot see

- Attacks that change only data; a rootkit that forges every view, or restores bytes between scans.
- Patched kernel code, hooked tables and secrets in memory: there is **no check** for these.
- Hiding has not been tried inside a running machine, and no hostile guest has attacked the
  readers. They are run against damaged copies of real memory (below).
- A running machine moves: a read is not one instant's picture, so a finding must be seen twice.
- No measurement shows that a machine never stalls while it is read.
- Two builds of one guest kernel, 6.18.66 on x86-64: the one in virtax 0.1.20 and 0.1.21, and the
  one in 0.1.23, 0.1.24 and 0.1.25 (the same image). The kernel of virtax 0.1.22 is a third build and is **not covered**: Underglass
  refuses it. No arm64. Memory plugged in while running is not read.
- After a restart, the running kernel is chosen by what each kernel's log says and by age. A dump
  taken within seconds of a restart could still be read as the wrong one.
- The largest fleet measured is 12 machines, on one worker. The worker itself is trusted.

## What was made during the hackathon

Everything in this repository was written from 25 December 2026 on; its history starts with the
three tests that decided whether to build it (`killers/`). Nothing is carried over from earlier work.
The host module's interface (three ioctls and their layouts) is virtax's own.

## In the repository

| Path | Holds |
|---|---|
| `crates/` | the program: interface, memory, profile, kernel, session, objects, page accounting, daemon, command line |
| `profile/`, `profiles/` | how the kernel profile is made, and the one built in |
| `proof/`, `host/`, `.github/workflows/` | virtax brought up on a runner and every claim checked on it |
| `media/` | the recordings, and the code that draws the pictures and the film from them |
| `docs/`, `brand/` | the documents, the sign and the covers |

## Licences

Apache-2.0 ([LICENSE](LICENSE)). The three ioctl layouts are virtax's, taken under the MIT choice of
its `abi.zig`; dependencies are used unmodified. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
