# underglass odd

Names the one machine of a fleet that is not like the others, and in what: a program, a listening port, a connection, a module, a BPF program or a file only it has.

Takes three machines or more; `--all` takes every machine of the worker. Exit status 1 when one differs. It compares what machines do, and says nothing about whether that is wrong.

```text
Which machine of a fleet is not like the others, and in what. Exits 1 when one differs

Usage: underglass odd [OPTIONS] [MACHINES]...

Arguments:
  [MACHINES]...  Three or more machines or memory dumps

Options:
      --all                Every machine on this worker
```

## Recorded

```text
$ underglass odd web1.mem web2.mem web3.mem web4.mem
web4 is not like the other 3.
It alone runs a program from /tmp/nc
It alone listens: nc on [::]:4444
It alone runs /tmp/nc -l -p 4444
It alone keeps shared memory /tmp/.cache
Its cached files take 17.8 MiB, where the middle of the fleet takes 5.9 MiB.

4 machines, 9 things every one of them has
machine  score  only here  lacking  programs  cached files  pages of its own
web4     14.8   5          0        388 KiB   17.8 MiB      52.9 MiB
web1     0.0    0          0        320 KiB   5.9 MiB       60.1 MiB
web2     0.0    0          0        364 KiB   5.9 MiB       42.4 MiB
web3     0.0    0          0        344 KiB   5.9 MiB       98.4 MiB
```

From virtax's published guest kernel (release 0.1.25) booted under QEMU with 256 MiB, its memory saved from outside; no virtax host

[All commands](README.md)
