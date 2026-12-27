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
[    0.608403]     --library
[    0.608404]     a572a17b0efcf78c2f5e5c21a8a8625a5e531c5cbda22a475b78d95919362f32
[    0.608405]   with environment:
[    0.608407]     HOME=/
[    0.608408]     TERM=linux
[    0.615037] knock (53) used greatest stack depth: 13288 bytes left
[    0.634331] virtax_guest: loading out-of-tree module taints kernel.
[    0.634593] virtax_guest: ready at sequence 0
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
