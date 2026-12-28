# underglass addr

Says what stands at an address: a function and how far into it, a field of one process's structure, a byte of a cached file, a place on a kernel stack.

Takes `0x…`, `phys:0x…`, a symbol or `symbol+0x10`; `--words N` names what the next words point to.

```text
What stands at an address of a machine's kernel: a function, a field of one process's structure, a byte of a cached file, a place on a stack

Usage: underglass addr [OPTIONS] <TARGET> <ADDRESSES>...

Arguments:
  <TARGET>        A machine or a memory dump
  <ADDRESSES>...  `0xffff…`, `phys:0x…`, a symbol, or `symbol+0x10`

Options:
      --words <WORDS>      Also name what the next N words from there point to [default: 0]
```

## Recorded

```text
$ underglass addr machine.mem 0xffff8a9142a56600 0xffff8a9142a57158 --words 6
0xffff8a9142a56600  field thread_info.flags of the task_struct of perl (68)
    object 6 of its slab, 4352 bytes each, 0x0 bytes into it, at 0xffff8a9142a56600
    cache task_struct

    the words from there
    0xffff8a9142a56600  0000000000080001  
    0xffff8a9142a56608  0000000000000000  
    0xffff8a9142a56610  0000000000000000  
    0xffff8a9142a56618  0000000000000001  
    0xffff8a9142a56620  ffffd29700728000  the kernel stack of perl (68), 0x0 bytes above its end
    0xffff8a9142a56628  0040000000000001  
0xffff8a9142a57158  field rcu_users.refs.counter of the task_struct of perl (68)
    object 6 of its slab, 4352 bytes each, 0xb58 bytes into it, at 0xffff8a9142a56600
    cache task_struct

    the words from there
    0xffff8a9142a57158  0000000000000002  
    0xffff8a9142a57160  0000000000000000  
    0xffff8a9142a57168  0000000000000000  
    0xffff8a9142a57170  0000000000000000  
    0xffff8a9142a57178  0000000000000000  
    0xffff8a9142a57180  0000000000000000
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
