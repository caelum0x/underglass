# Systems on top of virtax: three ideas, and the best one written out

Read on 25 December 2026. Source paths are relative to the virtax tree (commit bf3935b). Nothing here changes virtax.

## What is already taken (do not build)
READMEs read from GitHub on 25 December:
- Fork a cluster, inject faults, find the moment it was doomed: JahanzaibMohsin9/ramify (also reports a confirmed virtax bug).
- Fork a cluster and keep TCP: rhedwan/multiverse. Power-cut every combination: swiftbotlabs/blackout. Crash at every step: Makabeez/aftershock.
- Run copies weeks into the future: duongnq2798/later. Time-travel to the line that wrote a value: itssaharsh/whodunit.
- Restart an agent at any step: Lambersonistaken/snapreacher. One Python call returns in eight forks: zalana28/xorath.
- Many database branchers and Python SDKs.

`gh search repos` for "virtax ci", "virtax test cache", "virtax build", "virtax incremental", "virtax speculative", "virtax fuzz"
showed no entry about never repeating build or test work (only raj921/virtax-ci-test, an install check).

## The three

| | Name | One sentence | Days |
|---|---|---|---|
| 1 (best) | Unread | Any CI job restarts from the last instant at which it had not yet looked at anything your commit changed. | 6 |
| 2 | Schedules | From one deep instant of a running program, try thousands of thread schedules with a sched_ext scheduler in each fork. | 5 to 6 |
| 3 | Foresight | Run an agent's likely next command in forks before it asks, and hand over the result only when it is provably still valid. | 3 on top of 1 |

---

# Unread (working name)

## The claim
`unread run -- ./ci.sh` runs a job in a virtax machine and takes points along the way. For the next commit it starts a
machine from the deepest point whose past never looked at anything that commit changed, puts the new files in, and lets
the held system call go on. Work done before that point (database set-up, migrations, seeding, warm-up, earlier tests,
earlier compile steps) is not run again, and no build rules or annotations are written.

Prior art, to be said in the README: TeXpresso does this with fork() for one program, TeX. AFL and Nyx resume at a fixed
point before the input. Riker and Bazel skip whole commands. None of them resumes a whole machine (threads, servers,
kernel state) in the middle of a command.

## Why it works without touching virtax
- A point holds memory, processors, devices and disks of one instant (docs: concepts/points). A thread blocked inside a
  system call is just memory, so it is in the point and goes on in every fork.
- The guest kernel has FUSE with passthrough: `guest/linux/configs/6.18.66/x86-64.config:4830` (CONFIG_FUSE_FS=y),
  `:4834` (CONFIG_FUSE_PASSTHROUGH=y). fanotify is off (`:4821`), so FUSE is the way, and it is the better one: it
  sees lookups that fail, stat and directory listings, not only opens.
- Capture, create from point and exec are in the Apache-2.0 SDK: `sdk/rust/src/machines.rs:402` (capture), `:91`
  (create_from_point), `:191` (exec). `sdk/rust/examples/fork.rs` is the whole fork path, boot disk copy included.
- The host side of a capture: `worker/bin/src/work.rs:10001` held_still, pause at `:10131`, memory freeze at `:10174`.

## Parts
**In the guest: `unreadd` (Rust, static, the machine's command or a kept exec).**
- Mounts a FUSE file system over the workspace. The real tree sits in a directory that only unreadd holds a descriptor
  to (private mount namespace), so there is no second way in.
- Passthrough for file data: after the first open, reads and writes go straight to the backing file. Only first looks
  cost a round trip; entry and attribute cache time-outs are unlimited.
- Records each first observation: `(seq, cpu_time_of_job, kind, path, digest)`, with kind one of
  `content`, `attr`, `absent` (failed lookup), `listing` (digest of sorted names and kinds), `write-first`.
  A file the job created itself is never an input.
- readdirplus off (it would observe attributes nobody asked for). Directory size and mtime are presented as constants.
  A file's mtime is derived from the recorded tree, so an unchanged file never looks changed.
- The gate: when a point is due, unreadd stops answering all FUSE requests, keeps the one that triggered it, and says
  "point wanted, read set ends at seq N". Nothing can be observed after N, because the only answerer is waiting.
  This is the correctness argument, and it holds with any number of processes and threads.

**In the host: `unread` (Rust, uses the virtax SDK only).**
- Coordinator loop: hear "point wanted" on the exec stream, capture, store the node, send `go`.
- A fork cannot be told apart and does not need to be: it is waiting for a message. The original gets `go`. A fork gets
  `patch {files, deletions}` and then `go`, over a new exec into unreadd's unix socket (or `join` of the kept exec,
  `machines.rs` `join`).
- Egress set to nothing for the job (hermetic), so a fork has no outside connection to lose. Loopback services
  (Postgres, Redis inside the machine) survive, because nothing about 127.0.0.1 changes.

**In the kernel:** nothing of ours is needed for version one. Optional later: a BPF program that counts the job's CPU time
per cgroup, to drive the placement rule, and one that records external connections so a non-hermetic job is refused
rather than cached wrongly.

## Data structures
A trie of points, the only persistent state (redb or SQLite):

```
root key   = (image digest, command, variables, machine size, cpu model)
node       = { point_id, disk_id, parent, events: [(kind, path, digest)], job_seconds, log_offset, output_digest }
lookup(t)  = from the root, follow any child whose events all hold in tree t; return the deepest node reached
```
An event holds in `t` if the digest computed from `t` equals the recorded one (`absent` holds if the path is still
missing). Runs of different commits and branches share prefixes and add branches. One invariant: a node is valid for `t`
if and only if every observation on its path from the root holds in `t`.

## Where to put points (the part that is not plumbing)
A capture pauses the machine and costs about 0.12 s to be ready (docs: internals/performance, Capture), a region of
memory may have 64 layers (`worker/bin/src/work.rs:360`), and layers that points of other machines hold are not merged
(`work.rs:260`, mergeable). So a lineage can keep only a few dozen points, out of thousands of first observations.
- First run of a job: take one when at least x seconds of job CPU time have passed since the last (x grows, so the
  count stays under the cap).
- Every later run has the whole trace with times. Let `p_f` be the chance that file f changes, from `git log`. The chance
  that observation i is the first changed one is `p_i * prod_{k<i}(1 - p_k)`, and the work saved is then the job time at
  the last point before i. Choose K positions to maximise the expected saved time by dynamic programming, O(nK).
  The next run places its points there: just before the first read of the files people really edit.

## Proof that it is not wrong
`unread verify`: run the same commit from nothing beside the resumed run and compare exit status, the written files and
the log after `log_offset`. CI of the entry does this for a series of real commits of a public project and publishes the
table: seconds from nothing, seconds resumed, equal or not. Differences from time and randomness are listed, not hidden.

## Three minutes of video
1. A public project whose job brings up Postgres, applies its migrations one by one and runs integration tests
   (to be chosen on day 4 by measuring). Full run on screen with its real time.
2. Edit migration near the end. `unread run`: a database with all earlier ones applied is already there; only the rest runs.
3. Edit one test. Resume. Then `unread verify` beside it: same result.
4. `unread why`: the trie, and which file forced which restart point.
No numbers are promised here; they are what day 4 measures.

## First three days
- Day 1, on a GitHub-hosted runner (raj921/virtax-ci-test shows the install, run of 22 December green): oci machine,
  mount a trivial passthrough FUSE (crate `fuser`, its src/passthrough.rs), block one open, capture, start from the
  point, `exec` a message in, see the open return in the fork. Measure capture pause, start time, disk copy time, pool
  space per point. **Go or no-go on this.**
- Day 2: the observation set with all five kinds, the gate, the trie, lookup by tree digest, patch and go.
  Unit tests with a property test: random file programs, resumed output equals fresh output.
- Day 3: real jobs (Postgres migrations, a pytest suite, a C build). Find which observe everything early.
- Days 4 to 6: placement by history, verify mode, `why`, installer as one command and a GitHub Action, README, video.

## Risks, and the three-hour check for each
1. **Tools that look at everything first** (tsc, go build, jest's file map; pytest imports all test modules while
   collecting). Then the first point after their start is useless for source changes. Check: run unreadd in record mode
   only (no virtax needed) over ten real jobs and print at which fraction of the run each recently changed file was first
   observed. This number is the whole product; measure it first.
2. A blocked FUSE request does not survive capture and start from a point. Check: day 1.
3. Kept or running exec sessions in a fork behave differently than hoped. Fallback: unreadd listens on the machine's
   net and the coordinator reaches it by tunnel. Check: day 1.
4. The wall clock is set forward in a fork (docs: points, "sets the clock"), so a time-out running across a point fires.
   Check: resume a Postgres job from a point one hour old.
5. Pool space on a runner: each point keeps the pages written since the one before. Check: day 1, `df` per point.
6. A job that talks to the network cannot be cached soundly. Version one refuses it (egress nothing).

---

# 2. Schedules: deep concurrency testing

**One sentence.** Bring a real multithreaded server to the interesting instant once, then start many forks, each with a
sched_ext scheduler that orders the threads by its own seed (PCT, Burckhardt et al., ASPLOS 2010).

**Mechanism.** The oci kernel has no sched_ext (not in `x86-64.config`), so the target is an `efi` machine that boots a
distribution kernel with CONFIG_SCHED_CLASS_EXT (docs: build/efi; a point of an efi machine can be started, docs:
points). In the guest: a BPF scheduler with per-thread priorities and d priority change points held in a map; a uprobe
on chosen functions asks the host for a point; a small program notices the new vmgenid generation (a fork gets one, docs:
points), and waits for its seed. A failure is reported as (point, seed). Search: a tree of points, more forks where new
pairs of (lock site, lock site) orderings appear.

**Honest limits.** Scheduler control is not determinism: timers, interrupts and more than one processor still vary, so a
hit reproduces with a probability, which the tool measures and prints. Random scheduling under sched_ext exists
(scx_chaos in sched-ext/scx); what is new is starting it from a deep, frozen state. **Killers:** efi capture and start
fail or are slow on a nested-virtualization runner (check: one capture of a Debian cloud image, under 1 h); no chosen
distribution kernel has sched_ext (check: read its config, minutes); it finds no real bug in the week.

# 3. Foresight: a branch predictor for a computer

**One sentence.** While the model is still thinking, forks already run the commands it is likely to ask for next, and a
result is handed over only if nothing it observed has changed since.

**Mechanism.** The same observation file system as Unread. On each pause of the agent, capture, start one fork per
prediction (the project's test command after an edit, the build, the last failing test), run it, keep its output, written
files and read set. When the agent really asks: if the live machine's writes since the point do not meet the read set and
the command is the same, return the output and apply the written files; else run it for real. **Limits.** Valid only for
commands that stay inside the watched tree and do not use the network; speculative actions for agents are a known idea
(for API calls); the gain depends on how well the command is guessed. **Killers:** read sets too wide, so almost nothing
stays valid (check by recording a real agent session, 2 h); side effects outside the watched tree (refuse when seen).
