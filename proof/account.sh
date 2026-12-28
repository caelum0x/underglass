#!/usr/bin/env bash
# Whose memory is it, what happened, which machine differs and why it died, on a real virtax
# host (host/up.sh first). Each answer is checked against what was done inside the machines.
# Prints PROVEN, or every check that failed.
#
#   bash proof/account.sh target/release
set -uo pipefail
. ~/vx.env
bin=$(realpath "${1:?usage: proof/account.sh FOLDER-WITH-underglass}")
work=$(mktemp -d "$HOME/proof.XXXXXX")
cd "$work"
failed=()
say() { printf '\n=== %s\n' "$*"; }
under() { timeout 240 sudo "$bin/underglass" "$@"; }
check() {
    local what=$1
    shift
    if "$@"; then echo "PASS  $what"; else
        echo "FAIL  $what"
        failed+=("$what")
    fi
}
inside() { timeout 120 vx machine exec "$@"; }
holds() { jq -e "$@" >/dev/null; }
listener='use IO::Socket::INET; my $s = IO::Socket::INET->new(LocalPort => 4444, Listen => 1) or die; sleep'

say "a machine, a point of it, four forks"
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id)
vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
M=$(vx machine create "$boot" --name target --memory 2G --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id)
inside "$M" -- sh -c 'dd if=/dev/urandom of=/dev/shm/seed bs=1M count=64 status=none'
P=$(vx machine capture "$M" --name p --json | jq -r .id)
vx point wait "$P" 2>/dev/null
forks=()
for n in 1 2 3 4; do
    disk=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id)
    forks+=("$(vx machine create "$disk" --point "$P" --name "f$n" --net eth0="$net" --wait --json | jq -r .id)")
done
odd=${forks[2]}
echo "forks ${forks[*]}; the third will differ"
inside "$odd" -- sh -c "dd if=/dev/urandom of=/dev/shm/brought bs=1M count=96 status=none; nohup perl -e '$listener' >/dev/null 2>&1 &"
sleep 5

say "what the third fork wrote, and whose it is"
under memory "$odd" | tee memory.txt
under --json cost "$odd" "${forks[0]}" >cost.json || true
under --json memory "$odd" >memory.json
written=$(jq .bytes memory.json)
own=$(jq '.[0].own_bytes' cost.json)
echo "underglass memory counted $written bytes; the host module says the fork holds $own"
check "the pages counted are the pages the host module holds for the fork (within 10 %)" \
    test "$written" -ge $((own * 9 / 10)) -a "$written" -le $((own * 11 / 10))
check "the 96 MiB brought into the fork are named by their file" \
    holds 'any(.kinds[].owners[]; (.name | endswith("/dev/shm/brought")) and .bytes >= 90000000)' memory.json
check "the 64 MiB the point already held are not counted as the fork's own" \
    holds '[.kinds[].owners[] | select(.name | endswith("/dev/shm/seed")) | .bytes] | add // 0 | . < 8000000' memory.json

say "which machine is not like the others"
under odd "$M" "${forks[@]}" | tee odd.txt
under --json odd "$M" "${forks[@]}" >odd.json
check "the third fork is named" holds --arg m "$odd" '.members[0].name | contains($m)' odd.json
check "for its listener" holds 'any(.members[0].only[]; .aspect == "listening" and (.what | contains("4444")))' odd.json
check "and for the file it alone keeps" holds 'any(.members[0].only[]; .what | endswith("/dev/shm/brought"))' odd.json

say "what happened between two states"
one=${forks[0]}
under dump "$one" "$work/before.mem"
inside "$one" -- sh -c "echo deploy-arrived > /dev/kmsg; dd if=/dev/urandom of=/dev/shm/upload bs=1M count=32 status=none; rm /dev/shm/seed; nohup perl -e '$listener' >/dev/null 2>&1 &"
sleep 3
under diff "$work/before.mem" "$one" | tee diff.txt
under --json diff "$work/before.mem" "$one" >diff.json
check "the program started in between" holds 'any(.started[]; .command == "perl")' diff.json
check "the socket it opened" holds 'any(.opened[]; .state == "listen" and (.local | contains("4444")))' diff.json
check "the file that arrived" holds 'any(.files[]; (.path | endswith("/dev/shm/upload")) and .after >= 30000000)' diff.json
check "the file that left" holds 'any(.files[]; (.path | endswith("/dev/shm/seed")) and .after == 0)' diff.json
check "and what the kernel said" holds 'any(.log[]; .text == "deploy-arrived")' diff.json

say "what stands at an address"
under ps "$one" --json >ps.json
task=$(jq -r '[(.processes? // .)[] | select(.command == "perl")][0].address' ps.json)
under addr "$one" "$(printf '0x%x' "$task")" init_task | tee addr.txt
check "perl's task_struct is named as perl's" grep -q 'task_struct of perl' addr.txt

say "why a kernel died"
dead=${forks[1]}
inside "$dead" -- sh -c 'echo 0 > /proc/sys/kernel/panic; (sleep 1; echo c > /proc/sysrq-trigger) >/dev/null 2>&1 &'
sleep 8
under crash "$dead" | tee crash.txt
check "the panic and the process that caused it" grep -q 'panicked: sysrq triggered crash' crash.txt

say "what it came to"
if [ "${#failed[@]}" -eq 0 ]; then
    echo "PROVEN: memory, odd, diff, addr, crash"
else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
