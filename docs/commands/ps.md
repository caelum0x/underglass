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
62   1      1     0     S      0.8      sleep 86400
67   5      62    0     S      0.8      perl /root/listen.pl  HIDDEN from task-list, pid-index
68   6      62    0     S      0.8      perl /root/bpf.pl
69   7      62    1000  S      0.8      sleep 3001
70   8      62    0     S      0.8      sh -c sleep 3002 | sleep 3003
72   10     70    0     S      0.9      sleep 3002
73   11     70    0     S      0.9      sleep 3003
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
