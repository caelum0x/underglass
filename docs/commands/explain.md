# underglass explain

Says what a silent machine waits for: the tasks that cannot be woken, their kernel stacks, the disk requests the host has not answered and the end of the kernel log.

Exit status 0 when it could read the machine, 3 when it could not. It explains; it does not judge the machine.

```text
What a silent machine is waiting for, read from outside

Usage: underglass explain [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump

Options:
      --log <LOG>          Lines of the kernel log to show after the answer [default: 5]
```

## Recorded

```text
$ underglass explain stuck.mem
This machine is waiting for its disk.
The host has not answered 1 request to vda, the oldest for 41 s.
1 task blocked on it, the longest for 41 s: tokio-rt-worker (58).
2 tasks wait for a file system another task is still mounting and cannot be interrupted.
Its init (pid 1) is stuck in it: its thread tokio-rt-worker (58) waits for its disk to answer.

root (pid 1, state S, not run for 41 s) waits for another thread of its program
    __schedule+0x4d6
    schedule+0x22
    futex_do_wait+0x33
    __futex_wait+0x8e
    futex_wait+0x73
    do_futex+0xc6
    __x64_sys_futex+0x123
    do_syscall_64+0xa4
    entry_SYSCALL_64_after_hwframe+0x77

tokio-rt-worker (pid 58, state D, not run for 41 s) waits for its disk to answer
    __schedule+0x4d6
    schedule+0x22
    io_schedule+0x41
    bit_wait_io+0xc
    __wait_on_bit+0x2f
    out_of_line_wait_on_bit+0x8e
    ext4_commit_super+0xc2
    ext4_setup_super+0x113
    ext4_fill_super+0x1dd3
    get_tree_bdev_flags+0x12f
    vfs_get_tree+0x24
… 42 more lines
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
