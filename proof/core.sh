#!/usr/bin/env bash
# The core on a real virtax host (host/up.sh first): list, log, console, a dump, a stopped
# machine and the shared parent, each checked against what the machine itself says or wrote.
# Prints PROVEN, or every check that failed.
set -uo pipefail
. ~/vx.env
ug=$(realpath "${1:?usage: proof/core.sh PATH-TO-underglass}")
# A real disk: /tmp of this system lives in memory.
work=$(mktemp -d "$HOME/proof.XXXXXX")
cd "$work"
failed=()
say() { printf '\n=== %s\n' "$*"; }
under() { timeout 240 sudo "$ug" "$@"; }
# $1: what was checked; the rest: a command that must succeed.
check() {
    local what=$1
    shift
    if "$@"; then echo "PASS  $what"; else
        echo "FAIL  $what"
        failed+=("$what")
    fi
}
inside() { timeout 90 vx machine exec "$@"; }
# $@: a jq test that must be true of a file.
holds() { jq -e "$@" >/dev/null; }

say "a machine"
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id)
vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
M=$(vx machine create "$boot" --name target --memory 2G --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id)
echo "machine $M"
mark=UG$(date +%s%N)
inside "$M" -- sh -c "echo log-$mark > /dev/kmsg; echo console-$mark > /dev/console"
inside "$M" -- dmesg >guest.txt
check "the guest's own dmesg was taken" test -s guest.txt

say "list"
under list | tee list.txt
under --json list >list.json
check "list shows the machine with its kernel" \
    holds --arg m "$M" 'any(.[]; .machine == $m and .identity.release == "6.18.66" and .identity.processors > 0)' list.json

say "info"
under info "$M"

say "log against the guest's dmesg"
under log "$M" >log.txt
tail -n 8 log.txt
check "the log holds the line written to /dev/kmsg" grep -qF "log-$mark" log.txt
total=$(wc -l <guest.txt)
missing=$(grep -cvxF -f log.txt guest.txt)
echo "$((total - missing)) of $total lines of the guest's dmesg are in underglass log, byte for byte"
grep -vxF -f log.txt guest.txt | head -n 5
check "every line of the guest's dmesg is in the log" test "$missing" -eq 0

say "console"
under console "$M" | tee console.txt | tail -n 20
check "the console holds the line written to /dev/console" grep -qF "console-$mark" console.txt

say "a machine that answers nothing: its monitor is stopped, not one instruction of it runs"
monitors=()
for p in $(pgrep -f virtax-vmm); do
    if sudo ls -l "/proc/$p/fd" 2>/dev/null | grep -q kvm-vcpu; then monitors+=("$p"); fi
done
check "the machine's monitor was found" test "${#monitors[@]}" -ge 1
sudo kill -STOP "${monitors[@]}"
silent() { ! timeout 15 vx machine exec "$M" -- true >/dev/null 2>&1; }
check "the stopped machine answers no command" silent
under log --last 5 "$M" | tee stopped-log.txt
under console "$M" >stopped-console.txt
check "its log is still read from outside" test -s stopped-log.txt
check "its console is still read from outside" grep -qF "console-$mark" stopped-console.txt
sudo kill -CONT "${monitors[@]}"
check "and it runs again afterwards" inside "$M" -- true

say "a dump"
under dump "$M" "$work/machine.mem"
sudo du -h --apparent-size machine.mem
sudo du -h machine.mem
under log "$work/machine.mem" >dumped.txt
check "the log is read from the dump" grep -qF "log-$mark" dumped.txt

say "two forks of one point, read through their shared parent"
P=$(vx machine capture "$M" --name p --json | jq -r .id)
vx point wait "$P" 2>/dev/null
forks=()
for n in 1 2; do
    disk=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id)
    forks+=("$(vx machine create "$disk" --point "$P" --name "f$n" --net eth0="$net" --wait --json | jq -r .id)")
done
sleep 10
under list
under --json cost "${forks[@]}" "$M" >cost.json
status=$?
jq -r '(["machine","memory","own","read","view_ms","direct_ms","changed","wrong"] | @tsv),
    (.[] | [.machine, .memory_bytes, .own_bytes, .from_machine_bytes, (.view_milliseconds | floor),
            (.direct_milliseconds | floor), .changed_pages, .wrong_pages] | @tsv)' cost.json | column -t
check "no page differs where the machine never wrote" test "$status" -eq 0
check "the second fork is read from the module only where it wrote" \
    holds '.[1].from_machine_bytes < .[1].memory_bytes / 4 and .[1].wrong_pages == 0' cost.json
under log --last 3 "${forks[1]}"

say "what it came to"
if [ "${#failed[@]}" -eq 0 ]; then
    echo "PROVEN: list, log, console, stopped machine, dump, shared parent"
else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
