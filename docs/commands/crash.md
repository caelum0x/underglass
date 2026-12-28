# underglass crash

Says why a kernel died: what it said, the process it was serving and its parents, the instruction it stopped at with each register named, the trace, and who held the memory at that moment.

Exit status 1 when the kernel panicked or faulted. `--report FILE` explains a fault saved from a console against this machine's memory. Instructions are shown where the kernel reported a faulting one; a panic the kernel called itself has none.

```text
Why a machine's kernel died: what it said, the process it served, the instruction and its registers, and who held the memory. Exits 1 when the kernel did die or fault

Usage: underglass crash [OPTIONS] <TARGET>

Arguments:
  <TARGET>  A machine or a memory dump

Options:
      --report <REPORT>    Read the fault's text from this file (a saved console or `dmesg`) and explain it against this machine's memory
```

## Recorded

```text
$ underglass crash oom.mem
The kernel panicked: Out of memory: compulsory panic_on_oom is enabled.
It was running /bin/busybox sh -c x=$(/bin/busybox tr "\0" a </dev/zero); echo $x >/dev/null (66), started by /bin/busybox sh /init (1).
At that moment 3.8 MiB was free (1 %). Programs held 128.0 MiB (50 %), cached and in-memory files 61.9 MiB (24 %).
The largest holders: busybox (66) anonymous 127.8 MiB, shared memory /tmp/session-cache.bin 60.0 MiB, /bin/busybox 1.9 MiB.

the way there
    dump_stack_lvl+0x53
    dump_header+0x3f
    out_of_memory+0xbc
    __alloc_frozen_pages_noprof+0x10fc
    alloc_pages_mpol+0x43
    vma_alloc_folio_noprof+0x6b
    __handle_mm_fault+0x745
    handle_mm_fault+0x142
    do_user_addr_fault+0x173
    exc_page_fault+0x61
    asm_exc_page_fault+0x26

memory when it died

 128.0 MiB  memory of processes
             127.8 MiB  busybox (66) anonymous
                92 KiB  busybox (66) heap
                24 KiB  busybox (67) heap
                20 KiB  busybox (65) data of busybox
                20 KiB  busybox (66) data of busybox
                20 KiB  busybox (67) data of busybox
                20 KiB  init (1) data of busybox
                16 KiB  init (1) heap
                80 KiB  everything else

  61.9 MiB  cached files
              60.0 MiB  shared memory /tmp/session-cache.bin
… 62 more lines
```

From virtax's published guest kernel (release 0.1.25) booted under QEMU with 256 MiB, its memory saved from outside; no virtax host

[All commands](README.md)
