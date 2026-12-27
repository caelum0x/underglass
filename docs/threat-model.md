# Threat model

## Who is trusted

| Party | Trusted | Why |
|---|---|---|
| The worker, its kernel and virtax's host module | yes | Underglass reads through them. A worker that lies is not seen through. |
| Root on the worker | yes | Holding `/dev/virtax-control` is full power over every machine. |
| Anything inside a machine, its root and its kernel included | **no** | It chooses every byte Underglass reads. |

## What a hostile machine can try, and what stands against it

| It tries | What stands against it | How well this is shown |
|---|---|---|
| To switch the watcher off | Nothing of Underglass is inside | by design |
| To take a process off the task list and PID index | the slab and run queue views still hold it | on a changed copy of a real machine's memory |
| To take a module off its lists | the address tree and executable pages still hold it | on a changed copy |
| To loop or crash the reader with forged pointers and counts | bounded walks, no cycles, no `unsafe` in the crates that parse guest memory | 2,400 damaged copies of a real machine's memory and profile (`ug-damage`); **not attacked by a hostile guest** |
| To forge a trouble notice from a program | only records the kernel itself wrote are believed | proven on a live machine |
| To write terminal escapes into the operator's screen | control characters are shown, not sent | unit tested |
| To hide between two scans, or restore bytes before one | nothing | not defended |
| To forge every view consistently | nothing | not defended |
| To change only data | nothing | not defended |

A guest that controls its own kernel controls what that kernel writes, its log included.

## What Underglass itself could do, and what holds it

The daemon holds pages of every machine, so it is locked down before it reads the first one:

- a seccomp filter on every thread: of all ioctls only `regions`, `holds` and `read`; no `socket`,
  no `connect`, no `execve`;
- no core file and no tracing by other processes;
- under systemd: no capability, private network, read-only system;
- its socket and state are readable by root only.

`sudo underglass sandbox` tries each refusal on the kernel at hand:

![underglass sandbox](pictures/lockdown.png)

The other commands (`ps`, `log`, `explain` and the rest) run as root without that filter. They issue
the same three requests: the interface crate declares no other.

## What it is not

- Not attestation: nothing is signed, and the worker is trusted.
- Not a detector of rootkits in general: it looks for hidden processes, hidden modules and code
  nobody owns. It does not look at patched kernel code, hooked tables or secrets.
- Not a consistent snapshot.
