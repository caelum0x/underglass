#!/usr/bin/env bash
# Processes, modules, programs and waits on a real virtax host (host/up.sh first): each
# checked against what the machine says about itself, then a machine made to hang.
# Prints PROVEN, or every check that failed.
set -uo pipefail
. ~/vx.env
bin=$(realpath "${1:?usage: proof/objects.sh DIRECTORY-of-underglass TAMPER-TEST}")
tamper=$(realpath "${2:?the built tamper test}")
here=$(cd "$(dirname "$0")/objects" && pwd)
work=$(mktemp -d "$HOME/objects.XXXXXX")
cd "$work"
filler=/var/tmp/underglass-filler
trap 'sudo rm -f $filler' EXIT
failed=()
say() { printf '\n=== %s (%ss)\n' "$*" "$SECONDS"; }
under() { timeout 120 sudo "$bin/underglass" "$@"; }
check() {
    local what=$1
    shift
    if "$@"; then echo "PASS  $what"; else
        echo "FAIL  $what"
        failed+=("$what")
    fi
}
inside() { timeout 90 vx machine exec "$@"; }

say "a machine with work in it"
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id)
spare=$(vx disk from-image docker.io/library/debian:trixie-slim --name uspare --json | jq -r .id)
vx disk wait "$boot"; vx disk wait "$spare"
net=$(vx network create --name u --json | jq -r .id)
M=$(vx machine create "$boot" --name target --memory 2G --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id)
echo "machine $M"
inside "$M" -- sh -c "$(cat "$here/work.sh")"

say "ps, proc, lsmod, bpf from outside; the same asked inside"
under ps --json "$M" >before.json
inside "$M" -- sh -c "$(cat "$here/facts.sh")" >facts.txt
mkdir proc
for pid in $(jq -r '.[].pid' before.json); do under proc --json "$M" "$pid" >"proc/$pid.json" 2>/dev/null || rm -f "proc/$pid.json"; done
under ps --json "$M" >after.json
under lsmod --json "$M" >modules.json
under bpf --json "$M" >bpf.json
under ps "$M" | tail -n 14
under lsmod "$M"
under bpf "$M"
listener=$(jq -r 'map(select((.command_line // "") | endswith("listen.pl")))[0].pid' before.json)
under proc "$M" "$listener"
check "what is read from outside is what the machine says" \
    python3 -I "$here/compare.py" facts.txt before.json after.json modules.json bpf.json proc

say "nothing hidden is reported while processes come and go"
started=$(inside "$M" -- awk '/^processes/ { print $2 }' /proc/stat)
inside "$M" -- sh -c 'for i in 1 2 3 4; do setsid sh -c "while [ -e /root/ug-open ]; do /bin/true; done" </dev/null >/dev/null 2>&1 & done'
quiet=0
for round in $(seq 1 10); do under hidden "$M" >"hidden-$round.txt" && quiet=$((quiet + 1)) || cat "hidden-$round.txt"; done
ended=$(inside "$M" -- awk '/^processes/ { print $2 }' /proc/stat)
inside "$M" -- rm /root/ug-open
echo "$((ended - started)) processes were started during the ten scans"
check "ten scans of a churning machine report nothing ($quiet of 10 quiet)" test "$quiet" -eq 10

say "a dump, and a rootkit's tricks played on a copy of it"
under dump "$M" "$work/machine.mem"
sudo chown "$USER" machine.mem
check "what takes itself out of the lists is found in the tampered dump" \
    env UG_DUMP="$work/machine.mem" "$tamper" --ignored --nocapture

say "explain a healthy machine"
under explain "$M" | tee healthy.txt
check "a healthy machine is not said to wait for its disk" bash -c '! grep -q "waiting for its disk" healthy.txt'

say "make the machines hang: fill the host until virtax holds back every write"
free=$(df --output=avail -B1 / | tail -1)
sudo fallocate -l $((free - (6 << 30))) "$filler"
df -h / | tail -1
timeout 30 vx machine exec "$M" -- sh -c 'setsid sh -c "dd if=/dev/urandom of=/root/big bs=1M count=16; sync" </dev/null >/dev/null 2>&1 &' || echo "(the exec itself did not return)"
S=$(timeout 60 vx machine create "$spare" --name stuck --memory 2G --net eth0="$net" --json -- sleep 86400 | jq -r .id)
echo "a second machine, started on the full host: $S"
sleep 40
check "the second machine answers no command" bash -c "! timeout 20 vx machine exec $S -- true >/dev/null 2>&1"
# What a person sees of it, kept word for word.
{
    printf '$ vx machine exec %s -- true\n' "$S"
    timeout 60 vx machine exec "$S" -- true 2>&1
    echo "exit status $?"
} | tee silent.txt

say "explain the running machine whose sync hangs"
under explain "$M" | tee hung.txt
check "it is said to wait for its disk" grep -q "waiting for its disk" hung.txt
check "with the requests the host has not answered" grep -q "has not answered .* to vda" hung.txt
check "and the blocked sync by name" grep -Eq "(sync|jbd2[^ ]*) \([0-9]+\)" hung.txt

say "explain the machine that never came up"
under list
under explain "$S" | tee stuck.txt
check "it is said to wait for its disk, too" grep -q "waiting for its disk" stuck.txt
check "with its init stuck in it" grep -Eq "Its init \(pid 1\) is stuck|Its init \(.*, pid 1\) is blocked" stuck.txt
check "and its unanswered requests" grep -q "has not answered .* to vda" stuck.txt
under dump "$S" "$work/stuck.mem"

say "give the host its room back"
sudo rm -f "$filler"
sleep 20
check "the second machine answers again" inside "$S" -- true
under explain "$M" | tee healed.txt
check "and the first is no longer said to wait" bash -c '! grep -q "waiting for its disk" healed.txt'

say "what it came to"
if [ "${#failed[@]}" -eq 0 ]; then
    echo "PROVEN: ps, proc, stacks, lsmod, bpf, no false alarm, tampering found, a disk wait explained"
else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
