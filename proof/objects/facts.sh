# Runs inside the machine and says what it knows about itself.
tab="$(printf '\t')"
echo "@self $$"
for d in /proc/[0-9]*; do
    pid=; ppid=; uid=; name=
    while IFS="$tab" read -r key value rest; do
        case $key in Name:) name=$value ;; Pid:) pid=$value ;; PPid:) ppid=$value ;; Uid:) uid=$value ;; esac
    done 2>/dev/null <"$d/status"
    [ -n "$pid" ] || continue
    printf '@ps\t%s\t%s\t%s\t%s\t%s\n' "$pid" "$ppid" "$uid" "$name" "$(tr '\0' ' ' 2>/dev/null <"$d/cmdline")"
    cat "$d/stack" 2>/dev/null | while read -r _ symbol; do printf '@stack\t%s\t%s\n' "$pid" "${symbol%/*}"; done
    case "$(tr '\0' ' ' 2>/dev/null <"$d/cmdline")" in
    *listen.pl* | *bpf.pl*)
        for f in "$d"/fd/*; do printf '@fd\t%s\t%s\t%s\n' "$pid" "${f##*/}" "$(readlink "$f")"; done
        while read -r range perms offset _ _ path; do printf '@map\t%s\t%s %s %s %s\n' "$pid" "$range" "$perms" "$offset" "$path"; done <"$d/maps"
        printf '@cwd\t%s\t%s\n@exe\t%s\t%s\n' "$pid" "$(readlink "$d/cwd")" "$pid" "$(readlink "$d/exe")"
        for n in cgroup ipc mnt net pid time user uts; do printf '@ns\t%s\t%s\n' "$pid" "$(readlink "$d/ns/$n")"; done
        printf '@cgroup\t%s\t%s\n' "$pid" "$(cut -d: -f3 "$d/cgroup")"
        cat "$d"/fdinfo/* 2>/dev/null | while read -r key value; do case $key in prog_id: | prog_tag:) printf '@bpf\t%s\t%s\n' "${key%:}" "$value" ;; esac; done
        ;;
    esac
done
while read -r name _; do printf '@module\t%s\n' "$name"; done </proc/modules
