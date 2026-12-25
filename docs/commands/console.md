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
2026-12-25T05:03:33.736205Z  INFO virtax_init: starting the library library=c6cdac5c9cc08bfc3d370efd8bfc935ca73ad120faf9e5a668afa5bb55d4655f
2026-12-25T05:03:33.741836Z  INFO virtax_init::library: the loopback is up
2026-12-25T05:03:33.754458Z  INFO virtax_init::comeback: the guest module is loaded
2026-12-25T05:03:33.761607Z  INFO virtax_init::nets: the net is set net=eth0 interface=eth0 address=10.64.0.3 gateway=10.64.0.1 first=true
2026-12-25T05:03:52.466557Z  INFO virtax_init::nets: the net is set net=eth0 interface=eth0 address=10.64.0.3 gateway=10.64.0.1 first=true
2026-12-25T05:04:12.568575Z  INFO virtax_init::nets: the net is set net=eth0 interface=eth0 address=10.64.0.3 gateway=10.64.0.1 first=true
```

From https://github.com/caelum0x/underglass/actions/runs/51728223883

[All commands](README.md)
