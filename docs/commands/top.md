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
underglass 0.1.0  up 12s  machines 8  families 2  05:03:35 UTC
checks: hidden-process, hidden-module, unowned-code  sandbox: seccomp: 68 system calls, 3 ioctls, all else refused
MACHINE                     HOSTNAME  FAMILY    FROM      WRITTEN    NEW  SCANNED  TOOK    FOUND  NOTICES
mch_52a9195976d08d4338b7    source    1d9d41f9  -         3.3 MiB    0 B  0s       71.5ms  0      0
└ mch_3537f6de23c11445ced4  f5        1d9d41f9  captured  3.3 MiB    0 B  0s       65.1ms  0      0
└ mch_365362ce37c58d2b1379  f6        1d9d41f9  captured  3.3 MiB    0 B  0s       64.5ms  0      0
└ mch_5f4653c4aeda696bf9eb  f7        1d9d41f9  captured  3.3 MiB    0 B  0s       75.1ms  0      0
└ mch_ce3c5ad17486a43b6736  f1        1d9d41f9  captured  211.3 MiB  0 B  0s       67.0ms  0      0
└ mch_f0c4a750f2de75591c75  f4        1d9d41f9  captured  3.3 MiB    0 B  0s       57.5ms  0      0
└ mch_f48f471408df4911b0b4  f2        1d9d41f9  captured  5.5 MiB    0 B  0s       66.9ms  0      1
mch_fed7d56abcb8a30504ff    other     75e989d5  -         119.7 MiB  0 B  0s       45.1ms  0      1
```

From https://github.com/caelum0x/underglass/actions/runs/51728220825

[All commands](README.md)
