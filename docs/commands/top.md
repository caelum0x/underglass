# underglass top

The fleet as the daemon sees it: family, source, pages written, last scan, findings.

```text
The whole fleet as the daemon sees it, redrawn

Usage: underglass top [OPTIONS]

Options:
      --once                 Print once and end
      --interval <INTERVAL>  Seconds between redraws [default: 2]
```

## Recorded

```text
underglass 0.1.0  up 11s  machines 12  families 2  13:56:15 UTC
checks: hidden-process, hidden-module, unowned-code  sandbox: seccomp: 68 system calls, 3 ioctls, all else refused
MACHINE                     HOSTNAME  FAMILY    FROM      WRITTEN    NEW  SCANNED  TOOK    FOUND  NOTICES
mch_a5dcf6fa175983c65a67    other     6b159a3f  -         121.7 MiB  0 B  0s       21.4ms  0      1
mch_dc3086bd1fe4f43c869a    source    7da3d18a  -         3.3 MiB    0 B  0s       35.1ms  0      0
└ mch_1339f6652c5deddaeebd  f10       7da3d18a  captured  3.1 MiB    0 B  0s       30.9ms  0      0
└ mch_4ff7c0589147a0b0970e  f1        7da3d18a  captured  211.4 MiB  0 B  0s       35.1ms  0      0
└ mch_65e9810138b6fc9a4abe  f7        7da3d18a  captured  3.1 MiB    0 B  0s       33.3ms  0      0
└ mch_77e26029bda82b4915c6  f5        7da3d18a  captured  3.1 MiB    0 B  0s       33.6ms  0      0
└ mch_7efcac1f37c8f2a74b6b  f11       7da3d18a  captured  3.1 MiB    0 B  0s       31.9ms  0      0
└ mch_a8635eb9e7fac061598b  f8        7da3d18a  captured  3.1 MiB    0 B  0s       37.0ms  0      0
└ mch_b9bdacc3b05697f8f643  f9        7da3d18a  captured  3.1 MiB    0 B  0s       38.2ms  0      0
└ mch_d2715e512a4b749d01f1  f6        7da3d18a  captured  3.1 MiB    0 B  0s       34.6ms  0      0
└ mch_f2df74b2f5e5020872ee  f2        7da3d18a  captured  5.8 MiB    0 B  0s       38.8ms  0      1
└ mch_f860c8e4f2667b07d78f  f4        7da3d18a  captured  3.1 MiB    0 B  0s       32.9ms  0      0
```

From https://github.com/caelum0x/underglass/actions/runs/52118333258

[All commands](README.md)
