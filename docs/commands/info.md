# underglass info

Where the kernel of a machine stands, what it is, and what reading it cost.

```text
Where the kernel stands and what reading it cost

Usage: underglass info [OPTIONS] <TARGET>

Arguments:
  <TARGET>
```

## Recorded

```text
$ underglass info stuck.mem
hostname      stuck
kernel        6.18.66 (profile 6.18.66-083012a2)
processors    1
memory        1.9 GiB
uptime        41 s
command line  console=ttyS0 quiet panic=-1 root=/dev/pmem0 rootfstype=erofs rootflags=dax ro init=/init/root -- --library a572a17b0efcf78c2f5e5c21a8a8625a5e531c5cbda22a475b78d95919362f32
kernel code   physical 0x19600000, slid by 0x31200000
page table    0x1b630000, 4 levels
own layer     2.0 GiB
found in      3.2 ms, 4.0 MiB read in 1025 calls
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
