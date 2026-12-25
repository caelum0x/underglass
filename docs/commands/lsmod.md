# underglass lsmod

The modules by four views and an account of executable memory: every page mapped as code should have an owner.

Code inside a BPF JIT pack is counted, not reported as unowned.

```text
The modules of a machine, read from outside

Usage: underglass lsmod [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump
```

## Recorded

```text
$ underglass lsmod machine.mem
MODULE        CODE  AT                  SEEN IN
virtax_guest  4096  0xffffffffc0400000  module-list, kset, executable-areas

4194304 bytes mapped as code after boot; 0 bytes of filters in BPF packs; 0 stretches without an owner
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
