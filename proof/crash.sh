#!/usr/bin/env bash
# A guest kernel taken down on purpose on a real virtax host (host/up.sh first), then read from
# outside. Test machine of this run only. Prints PROVEN, or every check that failed.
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

boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name cboot --json | jq -r .id)
vx disk wait "$boot"
net=$(vx network create --name c --json | jq -r .id)
M=$(vx machine create "$boot" --name crashed --memory 2G --net eth0="$net" --wait --json -- sleep 86400 | jq -r .id)
echo "machine $M"

check "it reads as a machine before the crash" under info "$M"
# The call never returns: the kernel that would answer is the one taken down.
timeout 15 vx machine exec "$M" -- sh -c 'echo c > /proc/sysrq-trigger' || true
silent() { ! timeout 15 vx machine exec "$M" -- true >/dev/null 2>&1; }
check "the crashed machine answers no command" silent
under log --last 60 "$M" | tee crash-log.txt
check "the panic is read from outside" grep -qF "Kernel panic - not syncing: sysrq triggered crash" crash-log.txt
under explain "$M" || true
vx machine get "$M" || true

if [ "${#failed[@]}" -eq 0 ]; then echo PROVEN; else
    printf 'NOT PROVEN: %s\n' "${failed[@]}"
    exit 1
fi
