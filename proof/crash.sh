#!/usr/bin/env bash
# A guest kernel taken down on purpose on a real virtax host (host/up.sh first), then read from
# outside, both ways a machine can go: virtax's kernel restarts at once after a panic
# (panic=-1), and a machine that sets kernel.panic=0 stays down. Test machines of this run only.
# Prints PROVEN, or every check that failed.
set -uo pipefail
. ~/vx.env
ug=$(realpath "${1:?usage: proof/crash.sh PATH-TO-underglass}")
failed=()
check() {
    local what=$1
    shift
    if "$@"; then echo "PASS  $what"; else
        echo "FAIL  $what"
        failed+=("$what")
    fi
}
under() { timeout 240 sudo "$ug" "$@"; }
says() { grep -qF -- "$2" <<<"$1"; }
answers() { timeout 15 vx machine exec "$M" -- true >/dev/null 2>&1; }
silent() { ! answers; }
# What `explain` says now, printed and kept in `said`; its exit status is the function's.
explain() {
    local status=0
    said=$(under explain "$M" --log 0 2>&1) || status=$?
    printf '$ underglass explain %s\n%s\n' "$M" "$said" | sed -n '1,8p'
    return $status
}
# The call never returns: the kernel that would answer is the one taken down.
take_down() {
    printf '$ vx machine exec %s -- sh -c "echo c > /proc/sysrq-trigger"\n' "$M"
    timeout 15 vx machine exec "$M" -- sh -c 'echo c > /proc/sysrq-trigger' || true
}

net=$(vx network create --name c --json | jq -r .id)
machine() {
    local disk
    disk=$(vx disk from-image docker.io/library/debian:trixie-slim --name "d$1" --json | jq -r .id)
    vx disk wait "$disk" >/dev/null
    M=$(vx machine create "$disk" --name "$1" --memory 2G --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id)
    echo "machine $M ($1)"
    sleep 5
}

echo "== a machine that stays down"
machine stays
vx machine exec "$M" -- sh -c 'echo 0 > /proc/sys/kernel/panic'
take_down
check "the crashed machine answers no command" silent
check "explain answers" explain
check "it says why the kernel panicked" says "$said" "This machine's kernel has panicked: sysrq triggered crash."
check "and that it stays like this" says "$said" "it stays like this"
under log --last 60 "$M" >crash-log.txt
check "the panic is in the log read from outside" grep -qF "Kernel panic - not syncing: sysrq triggered crash" crash-log.txt
sleep 30
check "thirty seconds later it still answers no command" silent
check "explain answers then" explain
check "and says the same" says "$said" "This machine's kernel has panicked: sysrq triggered crash."
vx machine stop "$M" >/dev/null 2>&1
vx machine delete "$M" >/dev/null 2>&1

echo "== a machine as virtax makes it, which restarts at once"
machine restarts
take_down
# Either the dead kernel is what there is, or the next one has started: each must be told as
# what it is, and the command must never fail while the machine comes up again.
told() {
    says "$said" "This machine's kernel has panicked: sysrq triggered crash." ||
        says "$said" "Its kernel started "
}
for wait in 0 1 2 5; do
    sleep "$wait"
    check "explain answers $wait s after the look before" explain
    check "with the panic or with the new start" told
done
sleep 5
check "the machine answers again" answers
check "explain answers" explain
check "it says the kernel started a short while ago" says "$said" "Its kernel started "
check "and no longer says it has panicked" bash -c '! grep -qF "kernel has panicked" <<<"$1"' _ "$said"
inside=$(vx machine exec "$M" -- cat /proc/uptime | cut -d. -f1)
outside=$(under info "$M" --json | jq .identity.uptime_seconds)
echo "uptime inside $inside s, from outside $outside s"
check "the kernel read is the new one, by its uptime" test $((inside > outside ? inside - outside : outside - inside)) -le 3

if [ "${#failed[@]}" -eq 0 ]; then echo PROVEN; else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
