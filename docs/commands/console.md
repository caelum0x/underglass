# underglass console

What programs last wrote to the serial console, from the driver's transmit buffer: often the start program's own last words.

The buffer holds the last bytes only. Colour codes are taken out; other control characters are shown, not obeyed.

```text
What programs last wrote to the machine's serial console

Usage: underglass console [OPTIONS] <TARGET>

Arguments:
  <TARGET>
```

## Recorded

```text
$ underglass console stuck.mem
== ttyS0
2026-12-27T13:56:20.416068Z  INFO virtax_init: starting the library library=a572a17b0efcf78c2f5e5c21a8a8625a5e531c5cbda22a475b78d95919362f32
2026-12-27T13:56:20.422653Z  INFO virtax_init::library: the loopback is up
2026-12-27T13:56:20.435521Z  INFO virtax_init::comeback: the guest module is loaded
2026-12-27T13:56:20.443117Z  INFO virtax_init::nets: the net is set net=eth0 interface=eth0 address=10.64.0.3 gateway=10.64.0.1 first=true
```

From https://github.com/caelum0x/underglass/actions/runs/52118395996

[All commands](README.md)
