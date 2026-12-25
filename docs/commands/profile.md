# underglass profile

The kernel profiles: symbols and structure layouts of one exact guest kernel. `show` lists them, `make` builds one from a kernel image, its BTF and its configuration.

One profile is built in: virtax's guest kernel 6.18.66 on x86-64.

```text
Kernel profiles: what Underglass knows about one exact guest kernel

Usage: underglass profile [OPTIONS] <COMMAND>

Commands:
  make  From a kernel image, BTF of the same configuration and the configuration
  show  The profiles at hand
  help  Print this message or the help of the given subcommand(s)
```

[All commands](README.md)
