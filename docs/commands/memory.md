# underglass memory

Says whose every page of a machine is: each process's heap, stack and libraries, each cached file by its path, each kernel cache by name. On a running fork it counts the pages the fork holds of its own: what it costs its host beyond the point it came from.

Memory that is free inside the guest but held by the host, and file cache that could be dropped, are said first. `--all` counts every page of a running machine; `--map FILE` writes the owner of every frame.

```text
Whose every page of a machine's memory is: programs, files, kernel objects

Usage: underglass memory [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump

Options:
      --written            Count only the pages the machine has written since it started: what a fork costs its host beyond the point it came from
      --all                Count every page of memory, also of a running machine
      --top <TOP>          Owners named for each kind [default: 8]
      --map <MAP>          Write every frame's owner to this file, one line a run of frames
```

## Recorded

```text
$ underglass memory machine.mem --top 6
2.00 GiB of memory, every page accounted for.
1.89 GiB (94 %) is free inside the guest: the host keeps it for a machine that uses none of it.
4.0 MiB (0 %) is what programs themselves hold.

  1.89 GiB  free

  34.2 MiB  kernel image
              21.7 MiB  kernel code
               8.3 MiB  kernel constants
               3.1 MiB  kernel data
               1.0 MiB  kernel zeroed data

  32.0 MiB  the page array
              32.0 MiB  page descriptors

  11.0 MiB  reserved at boot
              11.0 MiB  taken before the page allocator ran (early tables, per-processor data)

  10.3 MiB  kernel objects (slab)
               1.8 MiB  kernfs_node_cache
               1.2 MiB  kmalloc, large
               1.2 MiB  kmalloc-4k
               416 KiB  task_struct
               380 KiB  ftrace_event_field
               320 KiB  kmalloc-1k
               5.0 MiB  everything else

  10.3 MiB  cached files
               3.8 MiB  /usr/bin/perl
               1.9 MiB  /usr/lib/x86_64-linux-gnu/libc.so.6
               1.2 MiB  raw blocks of disk 253:0
               956 KiB  /usr/lib/x86_64-linux-gnu/libm.so.6
               640 KiB  ext4 file without a name
… 33 more lines
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
