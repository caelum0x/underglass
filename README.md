![Underglass: the machine says nothing. We can still see why.](brand/cover.png)

Underglass reads running [virtax](https://virtax.dev) machines from outside, so that a machine which
answers nothing can still tell what it waits for, what runs in it and what has taken itself off the
lists, with nothing installed inside it.

[The film, 2 min 46 s](media/underglass.mp4) · [Start in five minutes](docs/start.md) ·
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
| Panic, oops, lockup, hung task and warning records | `watch` | recognised; not yet seen on a live machine |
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

## Measured

One worker on a GitHub runner (ubuntu-26.04 with KVM). The repository's Actions hold the runs.
The daemon and objects proofs passed again on the finished code, runs
[51731071918](https://github.com/caelum0x/underglass/actions/runs/51731071918) and
[51731068015](https://github.com/caelum0x/underglass/actions/runs/51731068015).

| What | Number | Run |
|---|---|---|
| Machines in one pass, memory in all | 8, 15 GiB | [51728220825](https://github.com/caelum0x/underglass/actions/runs/51728220825) |
| Read by that pass | 297 MiB | same |
| Slowest machine; whole pass asked and answered | 75 ms; 288 ms | same |
| Daemon resident memory afterwards | 118,620 KiB | same |
| Findings on clean machines | 0 | same |
| Processes and kernel stacks equal to the guest's `/proc` | 7 of 7 | [51728223883](https://github.com/caelum0x/underglass/actions/runs/51728223883) |
| Quiet scans while 4,311 processes started | 10 of 10 | same |
| Pages a fork of a 2 GiB machine holds of its own, after 10 s and 60 s | 988 and 1,116 (3.9 and 4.4 MiB) | [51728211899](https://github.com/caelum0x/underglass/actions/runs/51728211899) |
| A running machine's own pages, read by the first test script | 130 MB in 0.071 s | same |

The daemon can only read: it holds no capability, and seccomp refuses every other ioctl, sockets and
new programs (`sudo underglass sandbox` tries each).

## What it cannot see

- Attacks that change only data; a rootkit that forges every view, or restores bytes between scans.
- Patched kernel code, hooked tables and secrets in memory: there is **no check** for these.
- Hiding has not been tried inside a running machine, and the readers have not been attacked or
  fuzzed by a hostile guest.
- A running machine moves: a read is not one instant's picture, so a finding must be seen twice.
- No measurement shows that a machine never stalls while it is read.
- One guest kernel (6.18.66, x86-64). No arm64. Memory plugged in while running is not read.
- The largest fleet measured is 8 machines, on one worker. The worker itself is trusted.

## What was made during the hackathon

Everything in this repository was written from 25 December 2026 on; its history starts with the
three tests that decided whether to build it (`killers/`). Nothing is carried over from earlier work.
The host module's interface (three ioctls and their layouts) is virtax's own.

## In the repository

| Path | Holds |
|---|---|
| `crates/` | the program: interface, memory, profile, kernel, session, objects, daemon, command line |
| `profile/`, `profiles/` | how the kernel profile is made, and the one built in |
| `proof/`, `host/`, `.github/workflows/` | virtax brought up on a runner and every claim checked on it |
| `media/` | the recordings, and the code that draws the pictures and the film from them |
| `docs/`, `brand/` | the documents, the sign and the covers |

## Licences

Apache-2.0 ([LICENSE](LICENSE)). The three ioctl layouts are virtax's, taken under the MIT choice of
its `abi.zig`; dependencies are used unmodified. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
