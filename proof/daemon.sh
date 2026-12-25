#!/usr/bin/env bash
# The daemon on a real virtax host (host/up.sh first), installed as its users install it and run
# by systemd under its sandbox. Machines and forks come, write, complain and go; every claim is
# checked against what the daemon told. Prints PROVEN, or every check that failed.
set -uo pipefail
. ~/vx.env
repo=$(cd "$(dirname "$0")/.." && pwd)
built=$(realpath "${1:?usage: proof/daemon.sh PATH-TO-underglass}")
work=$(mktemp -d "$HOME/proof.XXXXXX")
cd "$work" || exit 1
failed=()
say() { printf '\n=== %s\n' "$*"; }
check() {
    local what=$1
    shift
    if "$@"; then echo "PASS  $what"; else
        echo "FAIL  $what"
        failed+=("$what")
    fi
}
# $1: seconds; the rest: a command tried twice a second until it succeeds.
until_() {
    local end=$((SECONDS + $1))
    shift
    until "$@"; do
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 0.5
    done
}
inside() { timeout 90 vx machine exec "$@"; }
ug() { timeout 120 sudo /usr/local/bin/underglass "$@"; }
# What the daemon knows now; `top --once` exits 4 while a machine is not yet looked at.
fleet() { ug --json top --once >fleet.json; [ -s fleet.json ]; }
on_fleet() { fleet && jq -e "$@" fleet.json >/dev/null; }
events() { ug --json watch --all --for 1 >events.jsonl; [ -s events.jsonl ]; }
# How many events answer a jq test.
count() { events; jq -s "[.[] | select($1)] | length" events.jsonl; }
row() { jq -r --arg m "$1" ".machines[] | select(.machine == \$m) | $2" fleet.json; }

say "install, as a user does"
sudo "$built" install
check "systemd runs the service" until_ 20 systemctl is-active --quiet underglass
# Quick enough to watch, slow enough that a scan by age cannot be mistaken for one by writing.
sudo sed -i -e 's/^min_interval_s = .*/min_interval_s = 2/' -e 's/^max_interval_s = .*/max_interval_s = 90/' /etc/underglass/config.toml
printf 'file = "/var/lib/underglass/metrics.prom"\n' | sudo tee -a /etc/underglass/config.toml >/dev/null
ug config check /etc/underglass/config.toml
sudo systemctl restart underglass
check "and runs with the edited file" until_ 20 systemctl is-active --quiet underglass
sudo journalctl -u underglass --no-pager -o cat | tail -n 4
# The line reaches the journal a moment after systemd calls the service started.
says_filtered() { sudo journalctl -u underglass -o cat | grep -q "sandbox seccomp"; }
check "the daemon says its system calls are filtered" until_ 10 says_filtered
check "the kernel has the filter on the daemon" \
    sh -c 'sudo grep -q "^Seccomp:[[:space:]]*2" "/proc/$(systemctl show -p MainPID --value underglass)/status"'
check "the daemon holds no capability" \
    sh -c 'sudo grep -q "^CapEff:[[:space:]]*0000000000000000" "/proc/$(systemctl show -p MainPID --value underglass)/status"'
check "a user without root cannot ask it" sh -c '! /usr/local/bin/underglass top --once >/dev/null 2>&1'
ug sandbox | tee sandbox.txt
check "the lock-down holds: other ioctls, sockets and programs are refused" grep -q "lock-down holds" sandbox.txt

say "two machines, booted apart"
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id)
vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
make_machine() { # name memory disk
    vx machine create "$3" --name "$1" --memory "$2" --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id
}
disk2=$(vx disk copy "$boot" --json | jq -r .id)
M=$(make_machine source 2G "$boot")
N=$(make_machine other 1G "$disk2")
echo "source $M  other $N"
check "the daemon finds both by itself" \
    until_ 40 on_fleet --arg m "$M" --arg n "$N" '[.machines[] | select(.machine == $m or .machine == $n) | select(.hostname != null)] | length == 2'
check "two boots are two families" on_fleet --arg m "$M" --arg n "$N" \
    '(.machines | map(select(.machine == $m))[0].family) != (.machines | map(select(.machine == $n))[0].family)'

say "three forks of the first"
P=$(vx machine capture "$M" --name p --json | jq -r .id)
vx point wait "$P" 2>/dev/null
forks=()
for n in 1 2 3; do
    disk=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id)
    forks+=("$(vx machine create "$disk" --point "$P" --name "f$n" --net eth0="$net" --wait --json | jq -r .id)")
done
F1=${forks[0]} F2=${forks[1]} F3=${forks[2]}
all_forks_from_source() {
    on_fleet --arg m "$M" --arg a "$F1" --arg b "$F2" --arg c "$F3" \
        '(.machines | map(select(.machine == $m))[0].family) as $f
         | [.machines[] | select(.machine == $a or .machine == $b or .machine == $c)
            | select(.family == $f and .parent.machine == $m)] | length == 3'
}
check "the forks are found, in the source's family, under the source" until_ 60 all_forks_from_source
check "the capture was told" test "$(count ".event == \"captured\" and .machine == \"$M\"")" -ge 1
ug scan >scan.txt
status=$?
head -n 12 scan.txt
check "five live machines, every check run on each, nothing found: exit 0" test "$status" -eq 0
check "and each was checked whole" \
    on_fleet '[.machines[] | select(.last.complete and .findings == 0 and (.last.checks | length) == 3)] | length == 5' 
ug top --once
ug show "$F1"

say "what a machine writes decides when it is looked at"
sleep 12
fleet
before1=$(row "$F1" .last.at_ms)
before3=$(row "$F3" .last.at_ms)
inside "$F1" -- sh -c 'dd if=/dev/urandom of=/dev/shm/big bs=1M count=200 status=none'
scanned_again() { fleet && [ "$(row "$F1" .last.at_ms)" -gt "$before1" ]; }
check "the fork that wrote 200 MiB is scanned again within 15 s" until_ 15 scanned_again
check "a fork that wrote little was left alone" test "$(row "$F3" .last.at_ms)" = "$before3"
echo "pages written: f1 $(row "$F1" .written_pages), f3 $(row "$F3" .written_pages); scan of f1 took $(row "$F1" .last.millis) ms, $(row "$F1" .last.bytes_read) bytes read"

say "a kernel's own trouble is told, a program's claim of it is not"
inside "$F2" -- sh -c 'echo "Out of memory: Killed process 1 (forged)" >/dev/kmsg; echo 2 >/proc/sys/kernel/tainted'
ug scan "$F2" >scan.txt
cat scan.txt
inside "$N" -- sh -c 'tail /dev/zero >/dev/null 2>&1; true'
ug scan "$N" "$F2" >scan.txt
tail -n 8 scan.txt
check "the real out-of-memory kill is told from outside" \
    test "$(count ".event == \"notice\" and .machine == \"$N\" and .notice.signal == \"out-of-memory\"")" -eq 1
check "the taint set in the fork is told" \
    test "$(count ".event == \"notice\" and .machine == \"$F2\" and .notice.signal == \"tainted\"")" -eq 1
check "the line a program forged is not" test "$(count '.event == "notice" and .notice.subject == "forged"')" -eq 0
ug scan "$N" "$F2" >/dev/null
check "told once, however often it is seen" \
    test "$(count ".event == \"notice\" and (.machine == \"$N\" or .machine == \"$F2\")")" -eq 2

say "a restart and a kill lose nothing and tell nothing twice"
events
told=$(wc -l <events.jsonl)
sudo systemctl restart underglass
until_ 20 systemctl is-active --quiet underglass
ug scan >/dev/null
pid=$(systemctl show -p MainPID --value underglass)
sudo kill -KILL "$pid"
came_back() { [ "$(systemctl show -p MainPID --value underglass)" != "$pid" ] && systemctl is-active --quiet underglass && fleet; }
check "systemd brings a killed daemon back" until_ 30 came_back
ug scan >/dev/null
events
jq -r '"\(.seq) \(.event) \(.machine) \(.notice.signal // "")"' events.jsonl
check "each machine came once" test "$(count '.event == "came"')" -eq 5
check "no clean machine was ever accused" test "$(count '.event == "found"')" -eq 0
check "nothing is told a second time" test "$(count '.event == "notice"')" -eq 2
check "the numbers go on where they were" test "$(jq -s 'map(.seq) | (. == (unique)) and length >= '"$told" events.jsonl)" = true
check "lineage is kept" all_forks_from_source

say "a machine goes"
vx machine stop "$F3" --force --wait >/dev/null
gone() { [ "$(count ".event == \"went\" and .machine == \"$F3\"")" -eq 1 ]; }
check "the daemon says it went" until_ 30 gone
check "and lists it no more" on_fleet --arg c "$F3" 'all(.machines[]; .machine != $c)'

say "a fleet of forks"
for n in 4 5 6 7 8 9 10 11; do
    disk=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id)
    vx machine create "$disk" --point "$P" --name "f$n" --net eth0="$net" --wait --json >/dev/null || echo "fork $n was not made"
done
sleep 5
began=$(date +%s%N)
ug --json scan >pass.json
status=$?
ended=$(date +%s%N)
jq -r '"\(length) machines, \(map(.size) | add / 1073741824) GiB of memory: one pass read \(map(.last.bytes_read) | add / 1048576 | floor) MiB, the slowest machine took \(map(.last.millis) | max | floor) ms"' pass.json
echo "the whole pass, asked and answered: $(((ended - began) / 1000000)) ms"
check "a pass over the whole fleet finds nothing and checks everything" test "$status" -eq 0
# How many forks fit is the runner's room for machines, not the daemon's.
check "with at least eight machines in it" test "$(jq length pass.json)" -ge 8
ug top --once

say "the programs installed beside it"
ug ps "$F1" | head -n 8
check "underglass ps reads a fork through the installed program" sh -c 'sudo /usr/local/bin/underglass ps '"$F1"' | grep -q sleep'

say "the commands it prints to put a machine aside are right"
ug quarantine "$F1" | tee quarantine.txt
while read -r line; do
    echo "+ $line"
    # shellcheck disable=SC2086
    timeout 90 $line >/dev/null || failed+=("quarantine command: $line")
done < <(grep '^vx ' quarantine.txt)
quarantined() {
    vx machine get "$F1" --json >quarantined.json &&
        jq -e '.phase == "paused" and .labels.underglass == "quarantine"' quarantined.json >/dev/null
}
check "the machine is paused and labelled" until_ 30 quarantined
jq -c '{phase, wanted, labels}' quarantined.json
check "the evidence point is there" sh -c 'vx point list --json | grep -q evidence-'
check "and a paused machine is still read" ug show "$F1"

say "numbers"
ug metrics >metrics.txt
grep -v '^#' metrics.txt | grep -E 'machines|families|scans_total|read_bytes|notices|list_errors'
check "the metrics file is kept" sudo grep -q '^underglass_machines ' /var/lib/underglass/metrics.prom
ug top --once
sudo du -h /var/lib/underglass/state.json
ps -o rss=,time= -p "$(systemctl show -p MainPID --value underglass)" | awk '{print "daemon resident memory " $1 " KiB, CPU time " $2}'
sudo journalctl -u underglass --no-pager -o cat | grep -vi "started\|stopp\|signal" | sort | uniq -c | head -20
ug show nosuchmachine >/dev/null 2>&1
check "an unknown machine exits 3" test "$?" -eq 3
events
jq -r 'select(.event == "scan-failed" or .event == "found") | "\(.event) \(.machine) \(.error // .finding.subject)"' events.jsonl

say "a process hidden in a copy of a live machine's memory, told by the daemon once, cleared once undone"
ug dump "$M" "$work/machine.mem"
sudo chown "$USER" "$work/machine.mem"
# /tmp of this system lives in memory; the test makes a copy of the dump.
check "hidden, found once, kept open, cleared when it is back in the list" \
    env UG_DUMP="$work/machine.mem" TMPDIR="$work" cargo test --quiet --release \
    --manifest-path "$repo/Cargo.toml" -p ug-daemon --test tamper -- --ignored

say "uninstall"
sudo /usr/local/bin/underglass uninstall --purge
check "the program, the service, the file and the state are gone" \
    sh -c '! test -e /usr/local/bin/underglass && ! test -e /etc/systemd/system/underglass.service && ! test -e /etc/underglass/config.toml && ! sudo test -e /var/lib/underglass/state.json'
check "the service no longer runs" sh -c '! systemctl is-active --quiet underglass'

say "what it came to"
if [ "${#failed[@]}" -eq 0 ]; then
    echo "PROVEN: install, sandbox, discovery, families, forks, three checks on a live fleet, scheduling, notices, restart, kill, gone, quarantine, metrics, hidden process, uninstall"
else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
