#!/usr/bin/env bash
# The kill tests K1 and K2 on a host with virtax (host/up.sh). Prints facts, decides nothing.
set -uo pipefail; . ~/vx.env; k() { timeout 240 sudo python3 -I killers/k1.py "$@"; }; say() { echo; echo "=== $*"; }
boot=$(vx disk from-image docker.io/library/debian:trixie-slim --name uboot --json | jq -r .id); vx disk wait "$boot"
net=$(vx network create --name u --json | jq -r .id)
grep -m1 "model name" /proc/cpuinfo; systemd-detect-virt; for f in ept unrestricted_guest enable_apicv nested; do echo "kvm_intel.$f $(cat /sys/module/kvm_intel/parameters/$f 2>/dev/null)"; done
M=$(timeout 60 vx machine create "$boot" --name t --memory 2G --net "eth0=$net" --json -- sleep 86400 | jq -r .id)
say "machine $M"; up=no; for i in $(seq 8); do timeout 15 vx machine exec "$M" -- true 2>/dev/null && { up=yes; break; }; sleep 5; done; echo "answers from inside: $up after $((i*5)) s at least"
[ $up = yes ] || { say "its own log"; timeout 20 vx machine logs "$M" | tail -80; say "its state"; timeout 20 vx machine get "$M" --json | jq . | head -60; say "the processes"; ps ax -o pid,etime,pcpu,stat,args | grep -iE "virtax|vmm|kvm" | grep -v grep | cut -c1-200
  say "what the host kernel says"; sudo dmesg | tail -25; say "worker's journal around the start"; sudo journalctl --no-pager -u 'virtax-worker*' -n 120 | cut -c1-260
  say "K1 without a talking machine"; timeout 60 sudo python3 -I killers/k1.py list; m=$(timeout 60 sudo python3 -I killers/k1.py list | awk 'NF && !/^#/ {print $1; exit}'); time timeout 120 sudo python3 -I killers/k1.py scan "$m"; say "the machine's own log, read from outside"; timeout 120 sudo python3 -I killers/k1.py log "$m"
  say "the start program's own words"; timeout 120 sudo python3 -I killers/k1.py near "$m" "INFO virtax" "WARN virtax" "ERROR virtax" "starting the library" "virtax-init: " "cannot load the lib" "panicked at" "traps: " "segfault"
  say "the console as the host keeps it"; timeout 15 script -qc "timeout 8 vx machine console $M" /dev/null < /dev/null | tail -30
  say "is it working or waiting"; for i in 1 2 3; do sudo python3 -I killers/k1.py list; sleep 4; done; p=$(pgrep -f "virtax-vmm" | while read -r x; do sudo ls -l /proc/$x/fd 2>/dev/null | grep -q kvm-vcpu && echo $x; done | head -1); top -H -b -n1 -p "$p" | tail -12; exit 3; }
vx machine exec "$M" -- cat /proc/version; vx machine exec "$M" -- sh -c 'grep -iE "kernel|system ram" /proc/iomem'
say "K1 list"; k list | tee list.txt; mem=$(k list | awk 'NF && !/^#/ {print $1; exit}'); echo "first memory name: $mem"
say "K1 kernel banner from outside"; time k scan "$mem"
say "K1 a mark written inside, found from outside"; mark="UGMARK$(date +%s%N)"; vx machine exec "$M" -- sh -c "echo $mark > /dev/shm/x; cat /dev/shm/x"; time k scan "$mem" "$mark"
say "K2 a fork and what it writes"; P=$(vx machine capture "$M" --name p --json | jq -r .id); vx point wait "$P" 2>/dev/null
C=$(vx disk copy "$(vx point get "$P" --json | jq -r '.disks[]|select(.name=="boot")|.disk')" --json | jq -r .id); vx disk wait "$C" 2>/dev/null
F=$(vx machine create "$C" --point "$P" --name f --net "eth0=$net" --wait --json | jq -r .id); echo "fork $F"
sleep 10; say "after 10 s"; k list; sleep 50; say "after 60 s"; k list
say "a fork at work"; vx machine exec "$F" -- sh -c 'for i in 1 2 3; do find / -xdev -type f 2>/dev/null | head -2000 | xargs cat > /dev/null 2>&1; done'; k list
say "versions"; vx version 2>/dev/null; cat ~/virtax/cluster.toml | grep -iE "release|version"
