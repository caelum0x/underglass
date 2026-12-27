# underglass metrics

The daemon's numbers in the Prometheus text format.

The daemon opens no network port; `[metrics] file` writes the same text for a textfile collector.

```text
The daemon's numbers in the Prometheus text format

Usage: underglass metrics [OPTIONS]
```

## Recorded

```text
underglass_machines 12
underglass_families 2
underglass_scans_total{result="complete"} 47
underglass_scans_total{result="incomplete"} 0
underglass_scans_total{result="failed"} 2
underglass_read_bytes_total 1931468800
underglass_notices_total 2
underglass_list_errors_total 0
```

From https://github.com/caelum0x/underglass/actions/runs/52118333258

[All commands](README.md)
