# Underglass: feature map

25 December: 1, 2, 3, 4, 5, 18, 21 and 29 are built and proven on a real machine (`live` workflow); the
rest is not built. v1 = in the hand-in, later = after it.

| # | Feature | What the user gets | When |
|---|---|---|---|
| 1 | Fleet discovery | every running machine on the worker, listed from the host module | v1 |
| 2 | Live read | a machine's memory read while it runs, no pause, no agent inside | v1 |
| 3 | Change-only scan | a fork is read only where it wrote; bytes read and RAM printed | v1 |
| 4 | Kernel profiles | offsets and symbols per virtax release, built from its pinned kernel | v1 |
| 5 | KASLR location | physical and virtual base found from memory alone; unknown kernel refused | v1 |
| 6 | Process list from outside | `underglass ps <machine>` | v1 |
| 7 | Hidden process detection | task list, PID index, slabs and runqueues compared | v1 |
| 8 | Module list and hidden modules | list, kset and unowned executable areas compared | v1 |
| 9 | Kernel code integrity | patched functions named by symbol | v1 |
| 10 | Self-patch attribution | jump labels, static calls and ftrace explained, not alarmed | v1 |
| 11 | Hooked table detection | syscall, interrupt and ops pointers leaving known text | v1 |
| 12 | Unowned executable pages | new exec memory backed by no file or program, reported as that | v1 |
| 13 | Secrets gate | a template with a private key or token is refused before forking, with the process | v1 |
| 14 | Fork diff | `underglass diff a b`: what differs, in pages, processes and modules | v1 |
| 15 | Shared hash tree | one root per scan; forks share unchanged subtrees | v1 |
| 16 | Signed scan records | ed25519 record chained to the parent root | v1 |
| 17 | Watch mode | repeated scans, finding reported once, with first-seen time | v1 |
| 18 | Offline dumps | the same checks on a flat memory dump | v1 |
| 19 | Locked-down daemon | read ioctls only, seccomp, unix socket, systemd unit | v1 |
| 20 | One-command proof | `prove.sh` on a fresh GitHub runner ends in PROVEN or says what was not | v1 |
| 21 | JSON output and exit codes | usable in scripts and before `vx machine capture` | v1 |
| 22 | Metrics | scan time, bytes, findings, in Prometheus text format | later |
| 23 | BPF program inventory | loaded programs and their hooks seen from outside | v1 if time |
| 24 | Sockets and open files per process | what a suspicious process talks to | later |
| 25 | Point scanning | a stored point checked without starting it (needs its layer chain) | later |
| 26 | Quarantine | label or stop a machine with a finding, through the public API | later |
| 27 | Machines over 3 GiB, plugged memory | the vmm's memory map honoured | later |
| 28 | arm64 and other guest kernels | more profiles | later |
| 29 | Why is it silent | `underglass log` and `underglass console`: the kernel log and the last console lines of a machine that answers nothing, read from outside; proven on 25 December on a machine that hung | v1 |
