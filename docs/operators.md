# For operators

## Where it runs

One daemon on each worker, as a systemd service. It asks virtax's host module, not the virtax API,
so it needs no key and no network, and it follows machines and forks as they come and go. Only one
worker has been tried; nothing gathers several into one view.

It is not a virtax host service: those run unprivileged, and `/dev/virtax-control` is root's.

## What it costs

From the daemon's proof on a GitHub runner with 12 machines of 23 GiB in all
([run](https://github.com/caelum0x/underglass/actions/runs/52118333258)):

| | |
|---|---|
| One pass over all of them | 486 MiB read, the slowest machine 38 ms, answered in 232 ms |
| Daemon memory afterwards | 157,916 KiB resident |
| CPU | systemd counted 971 ms over 37 s, most of it forced scans |
| State file | 16 KiB |

It reads; it asks no machine to pause. No measurement shows that a machine never stalls while it is
read.

## Settings

`/etc/underglass/config.toml`; `underglass config default` prints every setting with its
explanation, `underglass config check FILE` names every problem at once.

| Setting | Default | Change it when |
|---|---|---|
| `scan.min_interval_s` | 5 | a busy fleet costs too much CPU |
| `scan.max_interval_s` | 120 | a second write to a page must be seen sooner |
| `scan.written_pages` | 256 (1 MiB) | machines that write a little should be left longer |
| `scan.workers` | 2 | the worker has processors to spare |
| `scan.clear_after` | 2 | findings flap |
| `metrics.file` | off | a textfile collector should pick the numbers up (let the unit write there) |

## Watching it

- `underglass top`: what is scanned, how long it took, what is open.
- `underglass watch`: numbered events; `--since N` continues after a restart of the reader.
- `underglass metrics`: `underglass_machines`, `underglass_scans_total{result}`,
  `underglass_read_bytes_total`, `underglass_findings_total`, `underglass_notices_total`,
  `underglass_list_errors_total`, per machine open findings, written pages and scan age.
- `journalctl -u underglass`.

A restart or a kill loses nothing and tells nothing twice: the state is on disk.

## Notices

Besides findings, the daemon tells what a machine's own kernel reported: panic, oops, lockup, hung
task, out of memory, warning and taint. One notice for each kind and subject, however often it was
said. The taint flag of out-of-tree modules is left out, because virtax's guest module sets it on
every machine.

## When a machine has a finding

`underglass quarantine mch_…` prints four `vx` commands: keep a point as evidence, cut the way out,
label, pause. Underglass runs none of them.

## Things you may see

| Line | Means |
|---|---|
| `scan-failed … banner stands at none of the … places` | the machine was still booting, and is tried again; or it runs a kernel there is no profile for (below) |
| exit status 4 | nothing found, but a check could not run |

## Another guest kernel

A new virtax release may pin a new kernel. Underglass then refuses the machines rather than guess.
`profile/make.sh DIRECTORY` makes the profile (x86-64 Linux, Docker, pahole); name the file in
`profiles` of the configuration, or pass `--profile`.

## Limits you should plan with

- One kernel profile is built in: 6.18.66 on x86-64. No arm64.
- Memory plugged into a running machine is not read. The split above 3 GiB is unit tested only.
- The machine a fork came from is inferred and labelled as such.
