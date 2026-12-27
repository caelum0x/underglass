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
vx machine capture mch_4ff7c0589147a0b0970e --name evidence-4ff7c0589147
vx machine egress mch_4ff7c0589147a0b0970e eth0 --none
vx machine update mch_4ff7c0589147a0b0970e --label underglass=quarantine
vx machine pause mch_4ff7c0589147a0b0970e
```

From https://github.com/caelum0x/underglass/actions/runs/52118333258

[All commands](README.md)
