# underglass scan

Looks now, at the machines named or at all of them, or at memory dumps.

Exit status 0 nothing found, 1 a finding, 4 nothing found but not everything could be checked. So `scan "$M" && vx machine capture "$M"` captures only a machine with nothing found.

```text
Look at machines or dumps now; exits 1 on a finding, 4 if not all was checked

Usage: underglass scan [OPTIONS] [TARGETS]...

Arguments:
  [TARGETS]...  Machines or memory dumps; every machine of the worker when none is named

Options:
      --direct             Read the machines from this process, not through the daemon (needs root)
      --wait <WAIT>        Seconds to wait for the daemon's scan [default: 60]
```

## Recorded

```text
$ underglass scan hidden.mem
hidden.mem  host target  108.9 ms, 74.8 MiB read
  FOUND   hidden-process perl at 0xffff8a9142a56600: process perl (pid 68, uid 0) is alive and missing from task-list and pid-index: something took it out [pid 68] [seen in slabs, missing from task-list, pid-index]
  checked hidden-process (1 found, 92.0 ms)
  checked hidden-module (0 found, 4.2 ms)
  checked unowned-code (0 found, 2.5 ms)
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
