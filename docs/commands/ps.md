# underglass ps

The processes, found four ways: task list, PID index, slabs and run queues. A living process that one of the first two does not hold is marked HIDDEN.

NSPID is the number as the process counts itself inside its container. Exit status 0: it lists; `hidden` judges.

```text
The processes of a machine, read from outside

Usage: underglass ps [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump

Options:
      --threads            Every thread, not one line per process
      --view <VIEW>        Only what this one view shows [possible values: task-list, pid-index, slabs, run-queues]
```

## Recorded

```text
$ underglass ps hidden.mem
PID  NSPID  PPID  UID   STATE  STARTED  COMMAND
63   1      1     0     S      0.7      sleep 86400
68   5      63    0     S      0.7      perl /root/listen.pl  HIDDEN from task-list, pid-index
69   6      63    0     S      0.7      perl /root/bpf.pl
70   7      63    1000  S      0.7      sleep 3001
71   8      63    0     S      0.7      sh -c sleep 3002 | sleep 3003
73   10     71    0     S      0.8      sleep 3002
74   11     71    0     S      0.8      sleep 3003
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
