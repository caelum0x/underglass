# underglass quarantine

Prints the `vx` commands that put a machine aside in an order that keeps the evidence. None of them is run: Underglass holds no key to the API.

```text
Print the commands that would put a machine aside. None of them is run

Usage: underglass quarantine [OPTIONS] <MACHINE>

Arguments:
  <MACHINE>
```

## Recorded

```text
vx machine capture mch_ce3c5ad17486a43b6736 --name evidence-ce3c5ad17486
vx machine egress mch_ce3c5ad17486a43b6736 eth0 --none
vx machine update mch_ce3c5ad17486a43b6736 --label underglass=quarantine
vx machine pause mch_ce3c5ad17486a43b6736
+ vx machine capture mch_ce3c5ad17486a43b6736 --name evidence-ce3c5ad17486
```

From https://github.com/caelum0x/underglass/actions/runs/51728220825

[All commands](README.md)
