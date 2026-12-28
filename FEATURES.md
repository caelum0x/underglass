# Underglass: feature map

State on 27 December, on virtax 0.1.23. The pictures of the rows marked proven or dump are in `docs/pictures/`, drawn from `media/recordings/`.

- **proven**: checked on a real virtax machine by a workflow (`live`, `daemon`, `objects` or `crash`).
- **dump**: checked only on a copy of a real machine's memory.
- **part**: less than the row says; the note says what is missing.
- **not built**: there is no code for it. Do not claim it.

| # | Feature | What the user gets | State |
|---|---|---|---|
| 1 | Fleet discovery | every running machine on the worker, listed from the host module | proven |
| 2 | Live read | a machine's memory read while it runs, no pause asked for, no agent inside | proven; no proof measures that a machine never paused |
| 3 | Change-only scan | a machine is scanned again when it has written enough, or when its last look is too old | part: a scan reads what its checks need, not only written pages; forks do not share a parent's pages in the daemon |
| 4 | Kernel profiles | offsets and symbols of the pinned kernel | proven for virtax 0.1.23's kernel (6.18.66, x86-64); 0.1.20's was proven on 25 December; 0.1.22's is not covered |
| 5 | KASLR location | physical and virtual base found from memory alone; unknown kernel refused | proven |
| 6 | Process list from outside | `underglass ps <machine>` | proven: 7 of 7 processes of a container agree with its own `/proc` |
| 7 | Hidden process detection | task list, PID index, slabs and runqueues compared | dump |
| 8 | Module list and hidden modules | list, kset, module tree and executable pages compared | list proven, hidden module: dump |
| 9 | Kernel code integrity | patched functions named by symbol | not built |
| 10 | Self-patch attribution | jump labels, static calls and ftrace explained | not built |
| 11 | Hooked table detection | syscall, interrupt and ops pointers leaving known text | not built |
| 12 | Unowned executable pages | executable memory no module, BPF program or probe owns | no false alarm proven; finding one: dump. Code inside a BPF JIT pack is counted, not reported |
| 13 | Secrets gate | a template with a private key or token is refused before forking | not built |
| 14 | State and fork diff | `underglass diff a b`: changed pages by owner; programs, sockets, files, modules and log lines that came or went | dump (QEMU guest of virtax's kernel); `proof/account.sh` not yet run |
| 15 | Shared hash tree | one root per scan; forks share unchanged subtrees | not built |
| 16 | Signed scan records | ed25519 record chained to the parent root | not built |
| 17 | Watch mode | a finding told once, with first-seen time, cleared when gone | proven for kernel notices; for findings: dump |
| 18 | Offline dumps | the same checks on a flat memory dump | proven |
| 19 | Locked-down daemon | read ioctls only, seccomp, unix socket, systemd unit | proven |
| 20 | One-command proof | `prove.sh` on a fresh runner | not built; `proof/core.sh`, `proof/daemon.sh` and `proof/objects.sh` each prove their part |
| 21 | JSON output and exit codes | usable in scripts and before `vx machine capture` | proven |
| 22 | Metrics | scan time, bytes, findings, in Prometheus text format | proven |
| 23 | BPF program inventory | loaded programs seen from outside | proven: id and tag equal the kernel's |
| 24 | Sockets and open files per process | what a process talks to | proven |
| 25 | Point scanning | a stored point checked without starting it | not built |
| 26 | Quarantine | the `vx` commands that put a machine aside; none is run by Underglass | proven |
| 27 | Machines over 3 GiB, plugged memory | the vmm's memory map honoured | part: the split at 3 GiB is unit tested only; plugged memory is not read |
| 28 | arm64 and other guest kernels | more profiles | not built |
| 29 | Why is it silent | `log`, `console` and `explain` on a machine that answers nothing | proven |
| 30 | Whose every page is | `underglass memory`: one owner for every frame; on a fork, only the pages it holds of its own | dump of a real machine; a fork's own pages: `proof/account.sh`, not yet run |
| 31 | The machine that differs | `underglass odd`: what only one machine of a fleet runs, listens on, loads or keeps | dump (QEMU guests and real machines' memory) |
| 32 | What is at an address | `underglass addr`: symbol, structure field, file byte, stack, owner | dump of a real machine |
| 33 | Why it died | `underglass crash`: panic, process and parents, faulting instruction and registers, memory at death | panics: QEMU guests; a faulting instruction: only from a report written by hand against real code |

## Not yet shown

- Nothing has been hidden inside a running machine. Every hidden-object result comes from a changed copy of a
  real machine's memory.
- A hostile guest has not been tried against the readers: forged structures, loops, huge counts and memory
  that changes during a read. The walkers have bounds, which is not the same as having been attacked.
- The largest fleet measured is 12 machines, on one runner.
