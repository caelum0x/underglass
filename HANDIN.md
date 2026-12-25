# Hand-in: virtax holiday hackathon

Forms read on 25 December 2026 at [virtax.dev/hackathon](https://virtax.dev/hackathon) and
[/hackathon/submit](https://virtax.dev/hackathon/submit). Deadline **2 January 2027, 23:59 CET**.
The last hand-in counts, so an early one can be replaced.

## What only the owner can do, in order

1. Join the boxd Discord, channel `#virtax-hackathon` (every member must).
2. Star [boxd-sh/virtax](https://github.com/boxd-sh/virtax) (the form's human check).
3. Register the team (form 1).
4. Decide that the repository goes public, and make it public. Its history was scanned with
   gitleaks on 25 December (nothing found); its Actions logs become readable with it.
5. Watch `media/underglass.mp4` once.
6. Hand in (form 2), then open both links in a private window.

## Form 1: register your team

| Field | Paste |
|---|---|
| Team name (60 characters at most) | `Underglass` |
| Contact: name | the owner's name |
| Contact: email | the address that should get the prize mail |
| Contact: GitHub user | `caelum0x` |
| Add a member | none |
| Contact's country | the country a prize would be paid to |
| We agree to the rules and boxd's privacy notice | tick, after reading the rules |
| Send me news about virtax | leave unticked |

## Form 2: hand in your entry

| Field | Paste |
|---|---|
| Team name | `Underglass` |
| Your email | the one registered above |
| Code | `https://github.com/caelum0x/underglass` |
| Video | `https://github.com/caelum0x/underglass/raw/main/media/underglass.mp4` (opens once the repository is public; a YouTube or Loom link of the same file works too) |
| Demo (optional) | leave empty |
| What you built (3,000 characters at most) | the text below |

```text
Underglass reads every running virtax machine of a worker from outside. Nothing is installed in a machine and no pause is asked for.

Why: on 25 December a machine of ours answered nothing and `vx machine logs` refused ("phase: stopped"). Its memory was still there. A short script read it from the host in 0.084 s and found the last line its init had written; the reason was one line in the worker's journal (writes held while the host is low on room). Underglass is that script made into a tool.

How it uses virtax under the hood: a root daemon on the worker issues three ioctls of /dev/virtax-control, regions, holds and read, and nothing else (seccomp refuses the rest). It finds each guest kernel despite KASLR from its banner and page table, walks the guest's own page tables, and reads kernel structures whose layouts come from a profile of virtax's pinned 6.18.66 kernel, built outside any machine. holds tells it what each fork wrote, which decides what is looked at next; forks and other boots are told apart by where their kernels stand.

What it does: `explain` says what a silent machine waits for (blocked tasks, ORC-unwound kernel stacks, unanswered disk requests); `log` and `console` read its last words; `ps`, `proc`, `lsmod` and `bpf` show what runs inside; `hidden` compares four views of the processes and of the modules; a daemon follows the fleet and reports findings and the kernel's own trouble records (out-of-memory kills and taint shown live) once each, with exit codes for scripts.

Proven on a real virtax host in CI: 8 machines of 15 GiB scanned in one pass reading 297 MiB, slowest 75 ms; 7 of 7 processes and kernel stacks equal to the guest's /proc; 10 of 10 scans quiet while 4,311 processes started; the daemon installed, sandboxed, restarted, killed and uninstalled.

What it does not do: hidden processes and modules have been shown only on changed copies of a real machine's memory, not inside a running one; no check for patched kernel code or secrets; one guest kernel, x86-64; a hostile guest has not been tried against the readers.

All of it was written during the hackathon.
```

## Before the last hand-in, check

- The text above still matches [FEATURES.md](FEATURES.md).
- The film shows recorded output drawn by code, not a screen capture. The form says a screen
  recording is fine; if a judge asks to see it run, the Actions runs named in the README are it.
