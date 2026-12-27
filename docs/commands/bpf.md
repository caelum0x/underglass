# underglass bpf

The BPF programs loaded in a machine, with the id and tag the kernel gave them.

```text
The BPF programs of a machine, read from outside

Usage: underglass bpf [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump
```

## Recorded

```text
$ underglass bpf machine.mem
ID  KIND           NAME     TAG               UID  BYTES  ATTACHED
1   socket_filter  ugproof  59f4a931744dcdc6  0    28
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
