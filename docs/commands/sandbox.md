# underglass sandbox

Locks its own process down as the daemon does and then tries what must not work.

Run it on a new kernel before trusting the lock-down there.

```text
Lock this process down as the daemon is and try what must not work

Usage: underglass sandbox [OPTIONS]
```

## Recorded

```text
HOLDS   the ioctl that lists machines works: it works
HOLDS   any other ioctl of the module is refused: Operation not permitted (os error 1)
HOLDS   an ioctl of another kind is refused: Operation not permitted (os error 1)
HOLDS   a network socket is refused: Operation not permitted (os error 1)
HOLDS   a new unix socket is refused: Operation not permitted (os error 1)
HOLDS   being traced is refused: Operation not permitted (os error 1)
HOLDS   starting a program is refused: Operation not permitted (os error 1)
the daemon's lock-down holds on this kernel
```

From https://github.com/caelum0x/underglass/actions/runs/51728220825

[All commands](README.md)
