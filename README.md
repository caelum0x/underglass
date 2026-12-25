# Underglass

Reads every running virtax machine of a worker from outside. Nothing runs inside a machine and none is
paused. It finds hidden processes, hidden modules and kernel code that nothing owns, tells what a
machine's own kernel says went wrong, and says each of these once.

## Install on a worker

```sh
cargo build --release
sudo target/release/underglass install      # binary, service, completions, manual pages; starts it
sudo underglass top                         # the fleet, redrawn
sudo underglass watch                       # findings, as they appear and go
sudo underglass uninstall --purge           # takes away what install wrote, and nothing else
```

## The daemon

It lists the machines every second through the host module, so machines and forks that come and go are
followed without a word to the virtax API. A machine is scanned when it is new, when it was captured or
merged, when it has written 1 MiB of new pages (at most every 5 s), and in any case every 120 s. A fork
is shown under the machine it came from where that can be shown (the daemon saw the capture, or the
source's kernel started when its memory was made), and as a member of the same family otherwise:
machines of one family run one boot.

A finding is told when it first appears, with that time, and cleared when two scans that could have
seen it did not. A check that fails clears nothing. A restart, or a kill, loses nothing and tells
nothing twice.

Behind a seccomp filter the daemon can issue three ioctls, all of which read (`regions`, `holds`,
`read`), and can open no network connection and start no program. `sudo underglass sandbox` shows this
on the kernel it runs on. The service holds no capability.

| Command | What it does |
|---|---|
| `top [--once]` | the fleet: family, source, pages written, last scan, findings |
| `scan [MACHINE or DUMP]...` | look now; `scan "$M" && vx machine capture "$M"` captures only a machine with nothing found |
| `show MACHINE` | one machine with its open findings and notices |
| `watch [--all] [--for S]` | the events: came, captured, found, cleared, notice, went |
| `quarantine MACHINE` | prints the `vx` commands that put it aside; runs none |
| `metrics` | Prometheus text; `metrics.file` in the configuration keeps it for a textfile collector |
| `config check [FILE]`, `config show`, `config default` | the configuration |
| `list`, `log`, `console`, `info`, `dump`, `cost`, `profile` | one machine or dump, without the daemon |
| `ps`, `lsmod`, `hidden`, `proc`, `bpf`, `explain` | what runs inside, programs installed beside |

Every command takes `--json`. Exit codes: 0 nothing found, 1 a finding, 2 wrong command line, 3 could
not do its work, 4 nothing found but not everything could be checked.

Without a worker: `source.kind = "dumps"` follows a folder of memory dumps, and `scan FILE` reads one.

### Socket

`/run/underglass/underglass.sock`, root only. One JSON object a line, each with `"v": 1`:
`{"v":1,"op":"fleet"}`, `{"v":1,"op":"machine","machine":"mch_…"}`,
`{"v":1,"op":"scan","machine":null,"wait_ms":60000}`, `{"v":1,"op":"events","since":0,"wait_ms":10000}`,
`{"v":1,"op":"metrics"}`. Answers are `{"v":1,"reply":…,"data":…}`. Another version is refused.

## Measured

On a GitHub runner (ubuntu-26.04, one worker), `.github/workflows/daemon.yml`, run 51725442715, with
8 machines of 15 GiB in all (a source, forks of it and one other boot; the runner had room for no more):

- one pass over all of them read 313 MiB, the slowest machine took 60 ms, and the pass was answered in
  1.05 s (0.28 s in run 51724522139);
- no finding on any of these clean machines, with all three checks run on each;
- the daemon held 121 MiB of memory and had used 1.3 s of CPU time after 38 s of forced scans.

A process hidden in a copy of one of those machines' memory was told once, kept open, and cleared when
it was put back in the list. That was done in a dump, not inside a running machine.

## Limits

- A read of a running machine is not one instant's picture. A finding must be seen twice to count.
- A page written a second time does not raise the count of pages written; the longest interval bounds
  how long such a change waits.
- Data-only attacks, a rootkit that forges every view, and one that restores bytes between scans are
  not seen. Notices come from records the guest's kernel marked as its own: whoever controls that
  kernel controls them.
- The taint flag of out-of-tree modules is not told: virtax's own guest module sets it on every machine.
- Which machine a fork came from is inferred and labelled; the host module does not say.
- One kernel profile is built in (6.18.66, x86-64). Memory plugged into a running machine is not read.
- The worker is trusted.
