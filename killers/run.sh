#!/usr/bin/env bash
# The kill tests K1 and K2 on a host with virtax (host/up.sh). Prints facts, decides nothing.
set -uo pipefail; . ~/vx.env; k() { sudo python3 -I killers/k1.py "$@"; }; say() { echo; echo "=== $*"; }
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id); vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
M=$(vx machine create "$boot" --name t --memory 2G --net "eth0=$net" --wait --json -- sleep 86400 | jq -r .id)
say "machine $M"; vx machine exec "$M" -- cat /proc/version; vx machine exec "$M" -- sh -c 'grep -iE "kernel|system ram" /proc/iomem'
say "K1 list"; k list | tee list.txt; mem=$(k list | awk 'NF && !/^#/ {print $1; exit}'); echo "first memory name: $mem"
say "K1 kernel banner from outside"; time k scan "$mem"
say "K1 a mark written inside, found from outside"; mark="UGMARK$(date +%s%N)"; vx machine exec "$M" -- sh -c "echo $mark > /dev/shm/x; cat /dev/shm/x"; time k scan "$mem" "$mark"
say "K2 a fork and what it writes"; P=$(vx machine capture "$M" --name p --json | jq -r .id); vx point wait "$P" 2>/dev/null
C=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id); vx disk wait "$C" 2>/dev/null
F=$(vx machine create "$C" --point "$P" --name f --net "eth0=$net" --wait --json | jq -r .id); echo "fork $F"
sleep 10; say "after 10 s"; k list; sleep 50; say "after 60 s"; k list
say "a fork at work"; vx machine exec "$F" -- sh -c 'for i in 1 2 3; do find / -xdev -type f 2>/dev/null | head -2000 | xargs cat > /dev/null 2>&1; done'; k list
say "versions"; vx version 2>/dev/null; cat ~/virtax/cluster.toml | grep -iE "release|version"
