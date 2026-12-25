"""What the machine says about itself against what Underglass read from outside.

usage: compare.py FACTS BEFORE.json AFTER.json MODULES.json BPF.json PROC-DIRECTORY
"""
import json
import sys
from pathlib import Path

failed = []


def check(what, good, detail=""):
    print(("PASS  " if good else "FAIL  ") + what + (f"  {detail}" if detail else ""))
    if not good:
        failed.append(what)


facts = {}
for line in Path(sys.argv[1]).read_text(errors="replace").splitlines():
    if line.startswith("@self "):
        me = int(line.split()[1])
    elif line.startswith("@"):
        kind, *rest = line.split("\t")
        facts.setdefault(kind[1:], []).append(rest)
before, after, modules, bpf = (json.loads(Path(p).read_text()) for p in sys.argv[2:6])

# `vx machine exec` runs inside the machine's container, which counts processes its
# own way and sees no thread of the kernel: the outside view is cut down to it.
guest = {int(r[0]): r for r in facts["ps"] if me not in (int(r[0]), int(r[1]))}


def space(process):
    return next((n["number"] for n in process["namespaces"] if n["kind"] == "pid"), None)


container = space(next(p for p in before if (p["command_line"] or "").startswith("sleep 86400")))
first, second = ({p["namespace_pid"]: p for p in rows if space(p) == container} for rows in (before, after))
stable = [p for p in first if p in second and first[p]["address"] == second[p]["address"]]
print(f"outside: {len(before)} processes; in the machine's container: {len(first)}")


def same(ours, theirs):
    _, parent, uid, name, command = theirs
    # /proc appends what a kernel worker is doing to its name.
    named = name.startswith(ours["command"]) if ours["kernel_thread"] else name == ours["command"]
    line = (ours["command_line"] or "").strip()
    seen = (ours["namespace_parent"], ours["credentials"]["uid"][0], named, line)
    return seen == (int(parent), int(uid), True, command.strip())


wrong = [(p, first[p]["command"], guest.get(p)) for p in stable if p not in guest or not same(first[p], guest[p])]
check(f"ps: {len(stable) - len(wrong)} of {len(stable)} processes agree with the machine on number, parent, "
      "user, name and command line", not wrong and len(stable) >= 7, str(wrong[:4]))
unseen = [guest[p] for p in guest if p not in first and p not in second]
check(f"ps: every one of the machine's {len(guest)} processes is seen from outside", not unseen, str(unseen[:4]))
check("ps: nothing is reported hidden", not any(p["hidden_from"] for p in before + after))

theirs, total, equal, differ = {}, 0, 0, []
for pid, symbol in facts.get("stack", []):
    theirs.setdefault(int(pid), []).append(symbol)
for pid in stable:
    path = Path(sys.argv[6]) / f"{first[pid]['pid']}.json"
    if pid not in theirs or not path.exists():
        continue
    frames = json.loads(path.read_text())["stack"]["frames"]
    ours = [f"{f['function']}+{f['offset']:#x}" for f in frames if not f["scheduler"]]
    total += 1
    if ours == theirs[pid]:
        equal += 1
    else:
        differ.append((pid, first[pid]["command"], ours[:3], theirs[pid][:3]))
check(f"stacks: {equal} of {total} kernel stacks are /proc/<pid>/stack, frame by frame",
      total >= 7 and equal == total, str(differ[:3]))

programs = [r for r in guest.values() if ".pl" in r[4]]
check("two programs of the test run in the machine", len(programs) == 2, str(programs))
for row in programs:
    pid = row[0]
    ours = json.loads((Path(sys.argv[6]) / f"{first[int(pid)]['pid']}.json").read_text())
    of = lambda kind: [r[1:] for r in facts.get(kind, []) if r[0] == pid]
    fds = {(int(n), target) for n, target in of("fd")}
    seen = {(f["descriptor"], f["target"]) for f in ours["files"]}
    check(f"proc {pid}: the {len(fds)} open descriptors are those of /proc", fds == seen, str(fds ^ seen))
    maps = [" ".join(r[0].split()) for r in of("map") if "[vsyscall]" not in r[0]]
    mine = [f"{m['start']:x}-{m['end']:x} {m['permissions']} {m['offset']:08x} {m['name'] or ''}".strip()
            for m in ours["mappings"]]
    short = lambda lines: [" ".join([l.split()[0].lstrip("0")] + l.split()[1:]) for l in lines]
    check(f"proc {pid}: the {len(maps)} mapped ranges are those of /proc/maps", short(maps) == short(mine),
          str(sorted(set(short(maps)) ^ set(short(mine)))[:4]))
    check(f"proc {pid}: working directory and program", [of("cwd")[0][0], of("exe")[0][0]] ==
          [ours["directory"], ours["executable"]], str((of("cwd"), of("exe"), ours["directory"], ours["executable"])))
    spaces = {r[0].split(":")[0]: int(r[0].split("[")[1].rstrip("]")) for r in of("ns")}
    mine = {n["kind"]: n["number"] for n in ours["namespaces"]}
    check(f"proc {pid}: all {len(spaces)} namespaces", spaces == mine, str((spaces, mine)))
    # /proc shows no line at all until the unified hierarchy has been mounted.
    check(f"proc {pid}: control group", of("cgroup")[0][0] in ("", ours["cgroup"]), str((of("cgroup"), ours["cgroup"])))
    if "listen.pl" in row[4]:
        ends = {(s["family"], s["state"], s["local"]) for f in ours["files"] if (s := f["socket"])}
        check("sockets: the TCP port and the unix socket it listens on",
              {("inet", "listen", "0.0.0.0:7777"), ("unix", "listen", "/tmp/ug.sock")} <= ends, str(ends))

told = dict(facts.get("bpf", []))
ours = [p for p in bpf if p["name"] == "ugproof"]
check("bpf: the program loaded in the machine is listed with the kernel's own id and tag",
      len(ours) == 1 and str(ours[0]["id"]) == told.get("prog_id") and ours[0]["tag"] == told.get("prog_tag"),
      str((told, ours)))
listed = sorted(m["name"] for m in modules["modules"] if "module-list" in m["seen_in"])
check(f"lsmod: the modules of /proc/modules ({', '.join(listed)})", listed == sorted(r[0] for r in facts["module"]))
check("lsmod: each is seen in its list, in /sys/module and as executable memory",
      all(len(m["seen_in"]) == 3 for m in modules["modules"]), str(modules["modules"]))
strays = [s for s in modules["code"]["unowned"] if not s["in_bpf_pack"]]
check(f"code: all {modules['code']['executable']} bytes loaded as code after boot have an owner",
      not strays, str(strays[:4]))
sys.exit(1 if failed else 0)
