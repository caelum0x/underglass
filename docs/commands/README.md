# Commands

`underglass NAME`, one page each. A `TARGET` is a running machine (`mch_…`, needs root on its worker) or a memory dump (a file, on any computer).

Options every command takes: `--json`, and `--profile FILE` for a kernel profile. `--config FILE` and `--socket PATH` belong to the commands that speak to the daemon.

| Exit status | Means |
|---|---|
| 0 | done, nothing found |
| 1 | at least one finding |
| 2 | the command line is wrong |
| 3 | the command could not do its work |
| 4 | nothing found, but not everything could be checked |

## A machine that answers nothing

| Command | What it does |
|---|---|
| [`explain`](explain.md) | Says what a silent machine waits for: the tasks that cannot be woken, their kernel stacks, the disk requests the host has not answered and the end of the kernel log. |
| [`log`](log.md) | The kernel's log, read from its ring buffer in memory. |
| [`console`](console.md) | What programs last wrote to the serial console, from the driver's transmit buffer: often the start program's own last words. |
| [`info`](info.md) | Where the kernel of a machine stands, what it is, and what reading it cost. |

## What runs inside

| Command | What it does |
|---|---|
| [`ps`](ps.md) | The processes, found four ways: task list, PID index, slabs and run queues. |
| [`proc`](proc.md) | One process: identity, namespaces, open files and sockets, mapped memory and kernel stack. |
| [`lsmod`](lsmod.md) | The modules by four views and an account of executable memory: every page mapped as code should have an owner. |
| [`bpf`](bpf.md) | The BPF programs loaded in a machine, with the id and tag the kernel gave them. |
| [`hidden`](hidden.md) | Processes and modules missing from the lists they should be on, and code nobody owns. |

## The worker

| Command | What it does |
|---|---|
| [`daemon`](daemon.md) | Follows every machine of the worker, scans what is new or has written much, and tells each finding and notice once. |
| [`top`](top.md) | The fleet as the daemon sees it: family, source, pages written, last scan, findings. |
| [`scan`](scan.md) | Looks now, at the machines named or at all of them, or at memory dumps. |
| [`show`](show.md) | What the daemon knows of one machine, with its open findings and notices. |
| [`watch`](watch.md) | The events as they happen: came, captured, found, cleared, notice, went, scan-failed, scan-recovered. |
| [`quarantine`](quarantine.md) | Prints the `vx` commands that put a machine aside in an order that keeps the evidence. |
| [`metrics`](metrics.md) | The daemon's numbers in the Prometheus text format. |
| [`list`](list.md) | Every machine on the worker, straight from the host module, with what its kernel says it is. |

## Dumps and profiles

| Command | What it does |
|---|---|
| [`dump`](dump.md) | A machine's memory into a sparse flat file that the other commands read on any computer. |
| [`cost`](cost.md) | What reading these forks of one point costs when their shared parent is read once, and a check that no page differs where a fork never wrote. |
| [`profile`](profile.md) | The kernel profiles: symbols and structure layouts of one exact guest kernel. |

## Setup

| Command | What it does |
|---|---|
| [`install`](install.md) | Puts the programs, the service, the configuration, completions and manual pages in place and starts the service. |
| [`uninstall`](uninstall.md) | Takes away what `install` wrote, and nothing else. |
| [`config`](config.md) | Checks a configuration file, shows the settings in force, or prints the default file with every setting explained. |
| [`sandbox`](sandbox.md) | Locks its own process down as the daemon does and then tries what must not work. |
| [`completions`](completions.md) | The script that teaches a shell to complete `underglass`. |
| [`man`](man.md) | The manual page, or one for every command into a folder. |
