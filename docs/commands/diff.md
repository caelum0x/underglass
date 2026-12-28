# underglass diff

Says what happened between two states of a machine: which pages changed and whose they are now and were before, which programs started and ended, which ports opened, which files came and went, and what the kernel said.

The first state is a dump; the second a dump or the running machine.

```text
What happened between two states of a machine: the pages that changed and whose they are, the programs, connections, files and kernel messages

Usage: underglass diff [OPTIONS] <BEFORE> <AFTER>

Arguments:
  <BEFORE>  The earlier state: a memory dump
  <AFTER>   The later state: a dump, or the running machine itself
```

## Recorded

```text
$ underglass diff before.mem after.mem
In 31 s 20.9 MiB of memory changed.
Most of it now holds shared memory /tmp/upload.tar (12.5 MiB), page descriptors (432 KiB), taken before the page allocator ran (early tables, per-processor data) (344 KiB).
Started: /bin/busybox nc -l -p 5432 (73), /bin/busybox sleep 100000 (74), /bin/busybox sleep 100000 (82), 1 more.
Ended: /bin/busybox sleep 2 (69), /bin/busybox sleep 12 (70).
Newly listening: busybox on [::]:5432.
No longer in memory: shared memory /tmp/data.bin (4.0 MiB).

changed pages, by what holds them now

  12.5 MiB  cached files
              12.5 MiB  shared memory /tmp/upload.tar

   5.9 MiB  free

  1000 KiB  kernel objects (slab)
               192 KiB  proc_inode_cache
               112 KiB  task_struct
                80 KiB  dentry
                80 KiB  signal_cache
                44 KiB  radix_tree_node
                40 KiB  sighand_cache
                36 KiB  kmalloc-cg-192
                32 KiB  mm_struct
                28 KiB  maple_node
                28 KiB  vm_area_struct
                24 KiB  shmem_inode_cache
                20 KiB  ftrace_event_field
               284 KiB  everything else

   432 KiB  the page array
               432 KiB  page descriptors

   344 KiB  reserved at boot
… 75 more lines
```

From virtax's published guest kernel (release 0.1.25) booted under QEMU with 256 MiB, its memory saved from outside; no virtax host

[All commands](README.md)
