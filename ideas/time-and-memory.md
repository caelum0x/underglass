# 2026-12-25 HACK virtax: time and memory

## Do not build: the cluster fork (taken three times)
Consistent group point, forks that keep their TCP connections, fault search and "when was it doomed" were my first choice. Read on 25 December:
- github.com/JahanzaibMohsin9/ramify: tree of futures, walkback, delta-debugging of faults. Claims a confirmed virtax bug (boxd-sh/virtax#1903) and an rqlite bug (rqlite/rqlite#3205).
- github.com/swiftbotlabs/blackout: one-instant freeze with a check that it is one instant, power cuts over every subset of servers.
- github.com/rhedwan/multiverse: branches with TCP connections kept by eBPF address translation, bisect, traffic shadowing.
Their claims were read in their READMEs, not re-run.

## The idea: Sightglass
Read a whole fleet of machines from outside, without running one instruction in them, at a cost that follows what they wrote, not how much RAM they have.

virtax already knows which pages each machine wrote: they are the pages of its own copy-on-write layer. 500 forks of one template share almost all their memory. So the template is examined once, and each fork only where it differs. Sightglass answers, per machine and per point:
- which processes, kernel modules and sockets exist (read from the kernel's own structures, so a rootkit that lies to `ps` does not matter);
- whether kernel code, the syscall table or read-only data differ from the template;
- which executable pages are new and backed by no file (injected code or a JIT, reported as that, not as a verdict);
- whether a template holds private keys or tokens before it is forked 1,000 times (every fork gets them);
- a signed hash-tree root over the memory, so a point can be compared bit for bit after it travelled through the pool to another worker.

Who runs it: whoever rents out AI sandboxes or CI runners on virtax. No agent in the guest, nothing a tenant can switch off.

VMI itself is old (LibVMI, Volatility). New here: the change set comes free from virtax_host, so scanning a fleet costs megabytes, not all of its RAM. None of the 35 entries found by `gh search repos virtax` on 25 December describes it. whp-wessel/shade states that it reads no guest memory.

## Why it needs no core change
All paths below are in virtax's source.
- A point freezes the live layer of memory: `freezeRegion`, worker/kernel/zig/control.zig. The layer that was `own` keeps its name and becomes shared.
- Any root process may make a region over frozen layers: `createRegion`, control.zig:49 (refuses only an `own` layer and a layer that is not whole). The machine is not touched.
- `Control::read` returns the pages "as the region's machine sees them ... without its vmm", zero runs only named: worker/kernel/src/control.rs:289.
- `Control::holds` lists what one layer holds (control.rs:448). That is the change set.
- `Control::regions` lists region names and each `own` layer: control.zig `listRegions`.
- Device: `/dev/virtax-control`, mode 0600 (worker/kernel/c/control.c). The agent is a root systemd unit on the worker. A virtax host service is not enough, because it runs as `virtax-NAME` (docs setup/services).
- Never call `written`. It takes the marks that moves depend on (control.rs, comment on `written`). Sightglass only uses create, read, holds, regions, remove.
- Licence: bindings are written from worker/kernel/zig/abi.zig and c/abi.h, which REUSE.toml licenses as GPL-2.0-only OR MIT, so a program may build on them. The Rust crate in worker/kernel/src is not copied.

## Mechanism

### In the guest (once, at the template, while it is still trusted)
One `vx machine exec`: `/sys/kernel/btf/vmlinux`, `/proc/kallsyms`, `/proc/iomem`. That gives struct offsets, symbol addresses with this boot's KASLR slide, and the physical place of the kernel. The guest config has KASLR, modules and kallsyms on (guest/linux/configs/6.18.66/x86-64.config:278,491,916). BTF was not checked in the config: day 1. Every fork of the template shares these values.

### In the kernel
Nothing of ours is required. virtax_host does the work. Optional, last: an eBPF fentry on `virtax_fault` counting first writes per machine per second, to decide when a machine is worth a new point.

### In the host (Rust)
- `sg-abi`: the ioctls (create, read, holds, regions, remove).
- `sg-view`: a `PhysMem` trait over a short-lived view region; GPA to region offset; LRU page cache.
- `sg-walk`: x86-64 page-table walker, BTF reader (btf-rs or aya-obj, pick on day 1), task list, module list, per-task mm and VMAs (maple tree), socket tables.
- `sg-tree`: persistent Merkle tree. Leaf: BLAKE3 of a 4 KiB page. Inner fan-out 512, so one node is 2 MiB of memory. Nodes are content-addressed and immutable, so 500 forks share every unchanged subtree. Root signed with ed25519 together with point id and parent root.
- `sg-check`: rules over (baseline, changed pages). A changed kernel text page is explained byte by byte against `__jump_table` and ftrace sites (the kernel patches itself); what is left is an alarm.
- `sg-agent`: watches machines and points through the control API (Apache-2.0 SDK), captures on a schedule or on demand, keeps the layer lineage, serves results.

Data model:
```
Lineage  { machine, layers: [name], points: [(point_id, own_before_capture)] }
Baseline { template_point, btf, symbols, ram_map, tree_root, objects }
Scan     { point_id, parent_root, root, changed_pages, bytes_read, findings[] }
Finding  { kind, machine, point, gpa, symbol | pid, before_hash, after_hash }
```

Flow of one scan: capture, take the old `own` name as the new frozen layer, `holds` it, make a view over the lineage, read only held pages, update the tree, run the rules on the objects that live in those pages, remove the view.

## Proof in three minutes
1. One template, a few hundred forks on the runner.
2. In one fork, chosen by the viewer, load our own small test module that hides a process and patches one function. Inside that machine `ps` shows nothing.
3. `sightglass scan --all`: names the fork, the hidden pid, the module and the patched symbol. Prints bytes read against bytes of RAM in the fleet. Every number measured in that run.
4. A template with a planted key: refused before forking.
5. The same point on the scan side after a reload from the pool: same root.

## First three days
Day 1, kill tests, on a GitHub runner (15 GiB, kernel 7.0.0-azure, virtax_host loads: raj921/virtax-ci-test run 51028328886):
1. Capture one machine, find the frozen layer's name, `create` a view over it and the layers under it, `read` 4 KiB at the kernel's physical address, compare with the same bytes read inside the guest.
2. Measure held pages of a fork after 10 s and 60 s of idle and of work.
3. Capture cost and pause time on the runner.
Day 2: GPA map (including above 4 GiB and plugged memory), BTF, page walker, task and module list; compare with `ps` and `lsmod` inside, on idle and loaded guests.
Day 3: lineage across forks of forks and across the worker's layer merges; Merkle tree; kernel text rule with jump labels explained. Zero false alarms on 100 clean forks is the gate.
Then: executable-anonymous and secret rules (day 4), agent and CLI (day 5), CI proof and README (day 6), video (day 7).

## Risks
- Lineage. `listRegions` gives only `own`, not the chain. If frozen layer names cannot be followed across the worker's merges, read them from the worker's state on disk. Day 1.
- The worker's cleanup may remove our view, or fail to forget a layer we hold (`layer_in_use`, control.zig:225). Keep views short; restart the worker during a scan in the test.
- A point taken mid-update shows a half-linked list. All vCPUs are stopped, so it is rare but possible: bound every walk and rescan once.
- A guest that knows the tool can forge kernel structures (data-only attack). Code and table checks still hold; say this in the README.
- Each point is uploaded to the pool. A schedule of seconds may cost too much I/O on one disk: measure, then scan on demand.
- arm64 is out of scope. EFI guests with their own kernel need their own baseline.

## Second idea: Understudy
A fork that receives the original's traffic on the TCP connections it already had.
- At capture, the fork holds every socket with the original's sequence numbers. A tcx program on the original's tap (attached First; virtax attaches Last, worker/network/src/network.rs:498,695,915) clones inbound packets to the fork's tap with the address rewritten. The fork's output is never delivered: it is reassembled and compared byte by byte with the original's.
- Fork addresses differ (docs concepts/networks, "Addresses"), so a guest hook keeps the old address on `lo` before the capture.
- The hard part: once answers differ in length, the client's ACK numbers no longer fit the fork. A per-connection offset table rewrites them.
- Use: apply a config change, a migration or a patched binary in the fork and watch it answer real production requests, inside existing sessions.
- Near to multiverse's `shadow` (new HTTP requests over tunnels), different in that it mirrors live sessions. 7 days. Killer: the gap between the capture instant and the first mirrored packet. Test: fence the tap, capture, unfence into both, check 1,000 times that no connection resets.

## Third idea: gdb on a point
`gdb vmlinux -ex 'target remote :9000'` attaches to a point, or to a running machine, read-only, and nothing in the guest stops. A gdbstub serves memory through `sg-view` and registers from the saved state (worker/vmm/proto/virtax/vmm/saved.proto, `Processor.regs`, `sregs`). `reverse to the last point where *addr was different` is a binary search over layers. It shares the engine of Sightglass: build it as a fourth day feature, not as its own entry. Killer: getting the saved state bytes of a point from the pool or the worker's disk; test by decoding one on day 1.
