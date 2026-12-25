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
kernel        6.18.66 (profile 6.18.66-272533ab)
processors    1
memory        1.9 GiB
uptime        41 s
command line  console=ttyS0 quiet panic=-1 root=/dev/pmem0 rootfstype=erofs rootflags=dax ro init=/init/root -- --library c6cdac5c9cc08bfc3d370efd8bfc935ca73ad120faf9e5a668afa5bb55d4655f
kernel code   physical 0x3b000000, slid by 0x4600000
page table    0x3d030000, 4 levels
own layer     2.0 GiB
found in      1.2 ms, 1.9 MiB read in 485 calls
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
