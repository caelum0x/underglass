#!/usr/bin/env bash
# Writes media/recordings/ again from the runs they came from: the lines of the CI logs as they
# were printed, and the commands run here on the memory dumps those runs kept. GitHub keeps the
# dumps for ten days; after that the recordings in this folder are what is left of them.
#
#   bash media/record.sh [WORK-FOLDER]       needs gh (signed in), zstd, cargo
# No pipefail: a reader that stops at its first line closes the pipe on the writer.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
out=$repo/media/recordings
work=${1:-$(mktemp -d)}
slug=caelum0x/underglass
# The first silent machine; the daemon's proof; the proof of processes and waits; the kill tests.
silent=51713280286 daemon=52118333258 objects=52118395996 crash=52118327601 kill=51728211899
mkdir -p "$out" "$work"

log() { # run: its lines without job names, times and colours
    [ -s "$work/$1.log" ] || gh run view "$1" -R "$slug" --log >"$work/$1.log"
    cut -f3- "$work/$1.log" | sed -E $'s/\xef\xbb\xbf//; s/^[0-9T:.-]+Z //; s/\x1b\\[[0-9;]*m//g'
}
between() { awk -v a="$1" -v b="$2" 'index($0, a) == 1 { on = 1 } index($0, b) == 1 { on = 0 } on'; }
head_of() { # file, what it is, run
    printf '# %s\n# https://github.com/%s/actions/runs/%s\n\n' "$2" "$slug" "$3" >"$out/$1"
}

head_of silent.txt "25 December 2026: the first machine that answered nothing, lines of the run's log" $silent
{
    log $silent | grep -m1 '^=== machine'
    log $silent | between 'answers from inside' '=== its state'
    log $silent | grep -m1 -E '"made"'
    log $silent | grep -m1 'room: the disk.s writes wait for room' | sed -E 's/^.*(virtax_storage::vhost::room)/\1/'
    log $silent | between '=== K1 without a talking machine' '=== the machine' | grep -E 'held_pages|own layer|^read |offset='
    # The host's log begins each line with its time; the machine's own line is kept whole.
    # The first reader printed the colour codes of that line without their escape byte.
    log $silent | grep -m1 'starting the library  |' | sed -E 's/\[[0-9;]*m//g' |
        grep -oE '2026-12-25T02:59:53[0-9.]+Z \| +INFO +\| virtax_init +\| +starting the library'
    log $silent | between '=== is it working or waiting' '    ' | grep held_pages
} >>"$out/silent.txt"

head_of crash.txt "a kernel taken down on purpose on a real virtax host: the proof's own output" $crash
log $crash | between '== a machine that stays down' ' ##[group]' | between '== a machine' '##[group]' |
    grep -E '^(==|\$ |error:|  machine:|This machine|It is set|Its kernel|Nothing in|uptime inside|PASS|FAIL|PROVEN)' >>"$out/crash.txt"

head_of daemon.txt "the daemon on a real virtax host: its proof's own output" $daemon
{
    log $daemon | grep -m1 -A8 '^HOLDS'
    log $daemon | grep -m1 -E '^[0-9]+ machines, '
    log $daemon | grep -m1 '^the whole pass'
    log $daemon | between '=== a fleet of forks' '=== the programs' | between 'underglass 0.1.0' '=== the programs'
    log $daemon | grep -m1 -E '^pages written: '
    log $daemon | grep -m1 -E '^  NOTICE  out-of-memory'
    log $daemon | grep -E '^(PASS|FAIL|PROVEN|daemon resident)'
} >>"$out/daemon.txt"

head_of quarantine.txt "what quarantine prints: the daemon proof's output" $daemon
log $daemon | grep -m1 -A6 '^# Not run for you' >>"$out/quarantine.txt"
head_of events.txt "every event of the daemon proof, as number, event, machine, signal" $daemon
log $daemon | grep -E '^[0-9]+ (came|scan-failed|scan-recovered|captured|notice) mch_' >>"$out/events.txt"
head_of metrics.txt "some of what metrics printed at the end of the daemon proof" $daemon
log $daemon | grep -E '^underglass_[a-z_]+(\{[^}]*\})? [0-9.]+$' >>"$out/metrics.txt"

head_of objects.txt "processes, modules, programs and waits on a real virtax host: the proof's own output" $objects
log $objects | grep -E '^(PASS|FAIL|PROVEN|[0-9]+ processes were started|outside: )' | cut -c1-200 >>"$out/objects.txt"

head_of kill.txt "what a fork writes and what reading costs: the kill tests' own output" $kill
log $kill | between '=== K1 kernel banner' '=== versions' | grep -E '^(===|own layer|read |virtax-mch)' >>"$out/kill.txt"

# The commands, run here on the memory of the two machines of the objects run.
[ -d "$work/objects" ] || gh run download $objects -R "$slug" -n objects -D "$work/objects"
for name in machine stuck; do
    [ -f "$work/$name.mem" ] || zstd -q -d --sparse "$work/objects/$name.mem.zst" -o "$work/$name.mem"
done
cargo build --quiet --release --manifest-path "$repo/Cargo.toml" -p ug-cli -p ug-objects
cargo build --quiet --release --manifest-path "$repo/Cargo.toml" -p ug-objects --example hide_in_copy
built=$(cargo metadata --format-version 1 --no-deps --manifest-path "$repo/Cargo.toml" | jq -r .target_directory)/release
cd "$work"
[ -f hidden.mem ] || "$built/examples/hide_in_copy" machine.mem hidden.mem 68

head_of opening.txt "a virtax machine that never came up, as the run saw it, then as underglass read it" $objects
{
    cat objects/silent.txt
    printf '$ underglass explain %s\n' "$(sed -nE '1s/.* (mch_[a-f0-9]+) .*/\1/p' objects/silent.txt)"
    awk 'NF == 0 { exit } { print }' objects/stuck.txt
} >>"$out/opening.txt"

record() { # file, what it is, the command after `underglass`
    local file=$1 what=$2
    shift 2
    head_of "$file" "$what; underglass run on a memory dump kept by" $objects
    printf '$ underglass %s\n' "$*" >>"$out/$file"
    # Exit status 1 is a finding, not a failure of the recording.
    "$built/underglass" "$@" >>"$out/$file" 2>&1 || [ $? -eq 1 ]
}
record explain-stuck.txt "the machine that never came up" explain stuck.mem
record console-stuck.txt "what its start program last said" console stuck.mem
record info-stuck.txt "where its kernel stands" info stuck.mem
record ps-hidden.txt "a copy of a machine's memory with one process taken out of its lists" ps hidden.mem
record hidden.txt "the same copy" hidden hidden.mem
record scan-hidden.txt "the same copy" scan hidden.mem
record hidden-clean.txt "the machine as it was" hidden machine.mem
record proc.txt "one process of the machine as it was" proc machine.mem 68
record log-stuck.txt "the end of its kernel log" log --last 8 stuck.mem
record lsmod.txt "its modules" lsmod machine.mem
record bpf.txt "its BPF programs" bpf machine.mem
echo "recordings in $out"
