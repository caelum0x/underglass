# Start in five minutes

## What you need

- A virtax worker (x86-64, Linux, the host module loaded) and root on it. Proven with virtax 0.1.23.
- Machines on the guest kernel virtax publishes, 6.18.66 (the builds in 0.1.20, 0.1.21 and 0.1.23 to 0.1.25; not the one in 0.1.22). Underglass refuses a kernel it has no
  profile for.
- Rust 1.89 or newer, to build.

## On the worker

```sh
git clone https://github.com/caelum0x/underglass && cd underglass
cargo build --release && sudo target/release/underglass install
```

`install` copies the programs, writes the service, a configuration, shell completions and manual
pages, and starts the daemon. It writes down what it wrote; `sudo underglass uninstall --purge`
takes exactly that away again.

```sh
sudo underglass sandbox      # try what the daemon must not be able to do, on this kernel
sudo underglass top          # the fleet, redrawn
sudo underglass watch        # findings and notices as they come and go
```

![underglass top](pictures/fleet.png)

## A machine that answers nothing

```sh
sudo underglass list                  # every machine with its host module name
sudo underglass explain mch_…         # what it waits for
sudo underglass console mch_…         # what its programs last said
sudo underglass log --last 40 mch_…   # its kernel's log
```

![underglass explain](pictures/explain.png)

## Without a worker

The reading commands take a memory dump in place of a machine, on any Linux or macOS computer:

```sh
# on the worker
sudo underglass dump mch_… machine.mem    # sparse, readable by its owner only

# anywhere
cargo run --release -p ug-cli -- log machine.mem
cargo build --release -p ug-cli -p ug-objects -p ug-account
target/release/underglass ps machine.mem
target/release/underglass explain machine.mem
target/release/underglass memory machine.mem
```

A dump holds every secret the machine held. Delete it when you are done.

## In a script

```sh
sudo underglass scan "$M" && vx machine capture "$M"
```

`scan` exits 0 only when every check ran and found nothing ([the table](commands/README.md)).

Next: [every command](commands/README.md), [for operators](operators.md).
