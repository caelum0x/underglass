# underglass log

The kernel's log, read from its ring buffer in memory. Nothing in the machine has to run.

Timestamps are the kernel clock, in seconds after its boot.

```text
The kernel's log of a machine, also of one that answers nothing

Usage: underglass log [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump

Options:
      --last <LAST>        Only the last records
```

## Recorded

```text
$ underglass log --last 8 stuck.mem
[    0.637077]     --library
[    0.637079]     c6cdac5c9cc08bfc3d370efd8bfc935ca73ad120faf9e5a668afa5bb55d4655f
[    0.637081]   with environment:
[    0.637082]     HOME=/
[    0.637084]     TERM=linux
[    0.643844] knock (54) used greatest stack depth: 13288 bytes left
[    0.662139] virtax_guest: loading out-of-tree module taints kernel.
[    0.662409] virtax_guest: ready at sequence 0
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
