# underglass proc

One process: identity, namespaces, open files and sockets, mapped memory and kernel stack.

```text
One process of a machine, read from outside

Usage: underglass proc [OPTIONS] <TARGET> <PID>

Arguments:
  <TARGET>  A machine or a memory dump
  <PID>     Its number inside the machine
```

## Recorded

```text
$ underglass proc machine.mem 68
process       perl (pid 68, 1 threads, state S)
parent        63
in namespace  pid 5, parent 1
uid           [0, 0, 0, 0]
gid           [0, 0, 0, 0]
capabilities  000001ffffffffff
started       0.7 s after boot
command line  perl /root/listen.pl
executable    /usr/bin/perl
directory     /root
cgroup        /
namespaces    cgroup 4026531835, ipc 4026531839, mnt 4026532220, net 4026531833, pid 4026532219, time 4026531834, user 4026531837, uts 4026531838

open files
    0 /dev/null
    1 /dev/null
    2 /dev/null
    3 socket:[495]  inet stream listen  0.0.0.0:7777 -> -
    4 socket:[496]  unix stream listen  /tmp/ug.sock -> -
    5 /root/ug-open (deleted)

mapped memory
  55da7a9ec000-55da7aa30000 r--p 00000000  /usr/bin/perl
  55da7aa30000-55da7abde000 r-xp 00044000  /usr/bin/perl
  55da7abde000-55da7ad9a000 r--p 001f2000  /usr/bin/perl
  55da7ad9a000-55da7adaa000 r--p 003ae000  /usr/bin/perl
  55da7adaa000-55da7adad000 rw-p 003be000  /usr/bin/perl
… 61 more lines
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
