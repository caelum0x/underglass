# underglass hidden

Processes and modules missing from the lists they should be on, and code nobody owns.

Exit status 1 when there is a finding, 0 when there is none, 3 when it could not look. The example is a copy of a machine's memory in which one process was taken out of its lists with `cargo run -p ug-objects --example hide_in_copy`.

```text
What hides in a machine, read from outside

Usage: underglass hidden [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump
```

## Recorded

```text
$ underglass hidden hidden.mem
process perl (pid 67, uid 0) is alive and missing from task-list and pid-index: something took it out
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
