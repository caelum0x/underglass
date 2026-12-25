# Underglass

Written 2026-12-25, before the build. Virtax source at commit bf3935b.

## One sentence

Underglass reads every running virtax machine on a worker from outside, without running one instruction in it
or asking it to pause, and finds hidden processes, patched kernel code and planted secrets, at a cost that
follows what each machine wrote and not how much RAM it has.

This was the plan. Patched kernel code and planted secrets were not built: [FEATURES.md](FEATURES.md) says what
was, and the README, the film and the hand-in claim only that.

## Why this one

- Only worth doing on virtax: the copy-on-write module already knows which pages each fork wrote.
- Hard: kernel structures rebuilt from raw physical memory, page tables, cross-view detection of hidden objects,
  telling the kernel's own self-patching from tampering.
- Three read-only ioctls, no change to virtax, one worker is enough.
- Name: on 25 December `underglass` was free on crates.io, npm and PyPI; GitHub has 5 small repositories of that
  name (most stars: 4). Sightglass, the first name, is a Bytecode Alliance project.

Not chosen: rewriting secrets into TLS records (spinningfactory/kloak already patches the outgoing TLS record on
Kubernetes, AGPL-3.0, so it is a copy), and resume-CI-from-a-point (mostly a FUSE cache; weaker on "how hard").
The Jev model leaned to this one too, weakly (0.53, confidence 0.3).

## Corrections to the first write-up (ideas/time-and-memory.md), from the source

1. No view region, no capture and no layer lineage is needed. The `read` ioctl takes any region, the live one
   included (`worker/kernel/zig/control.zig`, `readPages`), and `holds(own)` of a fork lists what it wrote since it
   started (`holdsLayer`). `listRegions` gives region, own layer and memory name.
2. The guest kernel has NO BTF: `CONFIG_DEBUG_INFO_NONE=y` (`guest/linux/configs/6.18.66/x86-64.config:5514`).
   Do not read `/sys/kernel/btf/vmlinux`. But the guest kernel is one pinned, reproducible build
   (`guest/linux/build`, hashes in `guest/linux/sums`), so offsets and symbols are computed once per virtax release,
   outside any machine. Nothing is trusted from inside the guest.
3. Walking `init_task.tasks` does not find a hidden process: a rootkit unlinks it from that list. Detection must
   compare independent views.

## Mechanism

### Change set
`regions()` -> for each machine `(region, own, memory, size)`. `holds(own)` -> page runs. `read(region, run)` ->
bytes as the machine sees them. A fork that was never captured has in `own` everything it wrote. When `own`
changes (capture, merge), the agent reads the whole machine once and continues from the new name. It says so.

### Profile (once per kernel)
Built in CI from virtax's config and build script: the pinned image is rebuilt and its hash checked against
`sums`; a second build with `CONFIG_DEBUG_INFO_DWARF5=y` (no BTF options, `CONFIG_DEBUG_INFO_BTF_MODULES` adds
fields to `struct module`) gives offsets. Gate: the `System.map` of both builds agrees on every symbol we use.

### Finding the kernel (KASLR, both bases)
Search physical memory for the `linux_banner` text of the profile to get the physical base; read
`init_mm.pgd` and one known pointer to get the virtual slide; check 16 symbols resolve. Else refuse the machine.

### Cross-view
| Object | View 1 | View 2 | View 3 |
|---|---|---|---|
| Process | `init_task.tasks` | `init_pid_ns.idr` | carve `task_struct` slabs; runqueue `curr` |
| Module | `modules` list | `module_kset` / mod tree | executable vmalloc areas owned by nothing |
| Code | baseline bytes of kernel and module text | `__jump_table`, static calls, ftrace sites | BPF `prog_idr` |
| Tables | syscall handlers, IDT, key ops tables must point into known text | | |

An object present in one view and missing from another is a finding, with the views named. A live read can be
torn (the machine runs): a finding is reported only if a second read after 50 ms shows it again.

### Baseline and tree
The template machine is read once in full. `tree` keeps BLAKE3 leaves per 4 KiB page under nodes of 512; nodes are
content-addressed, so forks share every unchanged subtree. A scan is signed (ed25519): kernel profile hash,
machine, own layer, root, parent root, findings.

### Secrets gate
`underglass gate <machine>` scans a template for private keys and known token formats before it is forked, maps
each hit to a process, and exits non-zero. Use: `underglass gate "$M" && vx machine capture "$M"`.

## Where it runs

A root systemd unit on each worker (`/dev/virtax-control` is mode 0600, `worker/kernel/c/control.c`). It cannot be
a virtax host service, which runs as `virtax-NAME`. It only issues ioctls 16, 8 and 14. Holding that device is full
power over every machine on the worker: the daemon opens it, drops everything else (seccomp, no network but its
unix socket), and the CLI talks to the socket.

## Parts and files (public repository `underglass`, Apache-2.0)

```
crates/abi      src/lib.rs        our own bindings from abi.zig (MIT choice of GPL-2.0-only OR MIT)   owner A
crates/mem      src/{virtax,dump,cache}.rs   GuestPhys over virtax or over a dump file               owner A
crates/agent    src/{main,fleet,schedule,socket}.rs  daemon, machine discovery, change tracking       owner A
crates/cli      src/main.rs       scan, gate, watch, diff, ps, show                                   owner A
crates/walk     src/{profile,locate,paging,list,idr,slab,task,module,vmalloc,bpf}.rs                 owner B
profile/        build.sh, extract.rs   offsets and symbols from vmlinux DWARF (crate gimli)          owner B
crates/check    src/{text,jumps,tables,crossview,secrets}.rs                                         owner C
crates/tree     src/{tree,store,sign}.rs                                                             owner C
testkit/        hide.c (LKM: unlinks a task and itself, patches one function), plant.sh, fixtures.sh  owner C
prove.sh, .github/workflows/prove.yml   fresh runner to PROVEN                                       all
```

Exact versions of blake3, ed25519-dalek, gimli, zerocopy, clap and tokio are pinned on day 1 from crates.io; none
is chosen from memory. No virtax core code is copied. `hide.c` is GPL-2.0 and lives apart.

## Interfaces (freeze on day 1, hour 3)

```rust
// crates/mem, implemented by A, used by B and C
pub struct Run { pub start: u64, pub len: u64 }               // bytes, page aligned
pub trait GuestPhys {
    fn size(&self) -> u64;
    fn read(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError>;
    fn written(&self) -> Result<Vec<Run>, MemError>;            // runs of the own layer
}

// crates/walk, by B
pub struct Profile { pub kernel_sha256: [u8; 32], pub symbols: Symbols, pub offsets: Offsets }
pub struct Kernel<'a, M: GuestPhys> { /* mem, profile, phys_base, slide */ }
impl<'a, M: GuestPhys> Kernel<'a, M> {
    pub fn locate(mem: &'a M, profile: &'a Profile) -> Result<Self, WalkError>;
    pub fn translate(&self, table: u64, va: u64) -> Result<u64, WalkError>;
    pub fn tasks(&self, view: TaskView) -> Result<Vec<Task>, WalkError>;
    pub fn modules(&self, view: ModuleView) -> Result<Vec<Module>, WalkError>;
}
// every walk is bounded (count and depth); a bad pointer is an error with its address, never a panic

// crates/check, by C
pub enum Kind { HiddenTask, HiddenModule, TextPatched, TableHooked, UnownedExec, Secret }
pub struct Finding { pub kind: Kind, pub gpa: u64, pub symbol: Option<String>, pub pid: Option<u32>,
                     pub seen_in: Vec<String>, pub missing_from: Vec<String> }
pub fn check<M: GuestPhys>(k: &Kernel<M>, base: &Baseline, changed: &[Run]) -> Result<Vec<Finding>, CheckError>;
```
Socket: newline JSON. Requests `scan{memory}`, `gate{memory}`, `list`, `watch{every_ms}`; answer
`Scan{memory, own, root, parent_root, bytes_read, bytes_ram, millis, findings[]}`.

**Working without virtax.** `crates/mem/dump.rs` reads a flat physical-memory file. B and C boot the pinned kernel in
QEMU on any Linux and use `pmemsave 0 <size> mem.bin`; `testkit/fixtures.sh` makes clean and rootkitted dumps.

## First three hours (kill tests, GitHub runner, ubuntu-26.04)

Start from `test.sh` of raj921/virtax-ci-test (install, `rp_filter=2`, the two FORWARD rules), then append:

```bash
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id); vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
M=$(vx machine create "$boot" --name t --memory 2G --net eth0=$net --wait --json -- sleep 86400 | jq -r .id)
vx machine exec "$M" -- cat /proc/version
# K1: live read and change set
sudo python3 -I killers/k1.py list
sudo python3 -I killers/k1.py scan <memory-name-from-list>          # banner offset must appear
vx machine exec "$M" -- sh -c 'echo UGMARK$(date +%s%N) > /dev/shm/x; cat /dev/shm/x'
sudo python3 -I killers/k1.py scan <memory-name> UGMARK             # must be found
# K2: a fork writes little
P=$(vx machine capture "$M" --name p --json | jq -r .id)
C=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id)
F=$(vx machine create "$C" --point "$P" --name f --net eth0=$net --wait --json | jq -r .id)
sleep 10; sudo python3 -I killers/k1.py list; sleep 50; sudo python3 -I killers/k1.py list
# K3: the profile is buildable and is the kernel the machine runs
git clone https://github.com/boxd-sh/virtax && cd virtax && git checkout <tag of the installed version>
time guest/linux/build "$HOME/gk" x86-64 && sha256sum "$HOME/gk/bzImage" && grep x86-64 guest/linux/sums
```

| Kill test | Passes if | If it fails |
|---|---|---|
| K1 | banner and the mark are read from a running machine; run sums are at most the region size | try `/proc/<vmm pid>/mem` for reading (mapping is VM_MIXEDMAP, `worker/kernel/c/memory.c:127`); if `holds` is wrong too, NO-GO |
| K2 | fork's own layer under 15% of RAM after 60 s idle | the cost claim dies: NO-GO |
| K3 | rebuilt bzImage hash equals `sums`, and `/proc/version` in the machine matches `strings` of it | extract symbols from the released kernel file on the worker; offsets from a matching DWARF build; if neither, NO-GO |

Also in hour 3: confirm guest physical address equals region offset at 2 GiB (the banner offset against
`/proc/iomem` "Kernel rodata" read with `vx machine exec`). Larger machines come later, with the vmm's memory map.
`k1.py` has been syntax- and struct-size-checked here; it has not run against virtax.

### Result, 25 December 06:05: all three pass, GO

- K1: on a running machine with 2 GiB the banner was found in 0.09 s, a mark written inside was found from outside in 0.07 s (130 MB read, 41 runs).
- K2: a fork holds 933 pages (3.6 MB) after 10 s and 1,053 pages (4.1 MB, 0.2 % of its memory) after 60 s; after reading 6,000 files 17,536 pages (68 MB).
- K3: the guest kernel rebuilt from source is byte for byte the pinned one (272533ab...), 23 minutes on a runner.
- Kernel rodata at 0x1d800000 in /proc/iomem, banner at offset 0x1d8000a0: guest physical address equals region offset at 2 GiB.
- Learned: virtax holds back every write of a machine while its host has too little room; the runner needs its toolchains removed first (host/up.sh). Before that the machine hung without a word, and our reader showed the kernel log and init's own last lines from outside. That is feature 29, "why is this machine silent": `underglass log <machine>` and `underglass console <machine>`, and the opening of the video.

## Day plan

| Day | A | B | C | Gate |
|---|---|---|---|---|
| 25 Dec | K1, K2; abi, mem | K3; profile extractor | testkit dumps in QEMU | three kill tests pass or stop |
| 26 | dump + virtax backends | locate, paging, task list, idr | tree, text diff | `ps` equal to guest on a dump |
| 27 | agent, fleet discovery | slab carving, modules, vmalloc | jump labels, static calls, ftrace | zero text alarms on 100 clean forks |
| 28 | socket, CLI, watch | cross-view hardening on live machines | `hide.c`, cross-view checks | hidden task and module found live |
| 29 | change tracking across captures | BPF programs, per-process maps | secrets gate, tables | 300 forks on one runner, numbers logged |
| 30 | seccomp, systemd unit, installer | fuzz walkers with corrupted dumps (cargo-fuzz) | signing, `diff` | no panic in 1 h of fuzz |
| 31 | `prove.sh` green on a fresh runner | README: how it works, limits | attack suite | three green runs in a row |
| 1 Jan | video, README, licences | clean-clone check | numbers table from CI logs | hand in (deadline 2 Jan 23:59 CET) |

Hand-in itself (form, public repository) is the lead's or owner's step, not part of this design.
Cut order if late: BPF, signing, watch, secrets. Never cut: cross-view, text attribution, zero-false-alarm gate.

## What the video shows (3 minutes)

1. One runner, a template, as many forks as the runner holds (count measured, not promised).
2. In one fork picked at random, load `hide.ko`. Inside it `ps` and `lsmod` show nothing.
3. `underglass scan --all`: the fork, the hidden pid, the module, the patched symbol. Bytes read against fleet RAM.
4. The other forks: clean. The machine never paused (a counter inside it keeps a steady tick).
5. A template with a planted private key: `gate` refuses it and names the process.
6. The CI run that did all of this, open in the browser.

## What we must not claim

- Not "first VMI": LibVMI, Volatility and others exist. Ours is the fleet cost model on copy-on-write layers.
- Not "detects rootkits" in general. Detects the listed kinds. Data-only attacks and a rootkit that forges every
  view, or restores bytes between scans, are not seen.
- Not "attestation": the signature says what the worker's scanner read, and the worker is trusted.
- Not a consistent snapshot: a live read is not atomic.
- Not efi machines, arm64, other kernels, or machines above the tested size.
- No number that did not come out of a logged run. No claim about several workers: only one is tested.
- Not "no overhead": say the measured scanner CPU time.

## Risks left after the kill tests

- Cross-view through slabs is the most work (B, days 27 to 28). Fallback: IDR plus runqueues, and say so.
- Kernel self-patching produces false alarms. The gate on 27 December is zero on 100 clean forks.
- The worker captures or merges while we read: `own` changes, a `read` still answers for the region. Handle
  `no_such_region` when a machine stops.
- A judge asks why not inside the guest: a tenant with root can switch a guest agent off or blind it.
