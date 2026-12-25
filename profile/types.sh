#!/usr/bin/env bash
# Runs inside virtax's kernel builder, in the unpacked kernel source with its .config in place:
# compiles one file that declares every structure a walker may ask for, with debug information.
set -euo pipefail
kept=${1:?the configuration that must come out unchanged}

make -s olddefconfig
# A configuration that resolves differently here would give other layouts.
diff <(grep -v '^#' "$kept") <(grep -v '^#' .config)
make -s -j"$(nproc)" prepare

# Public headers and the private ones that hold a structure read from outside.
headers=(
    linux/sched.h linux/sched/signal.h linux/sched/task.h linux/mm.h linux/mm_types.h linux/mmzone.h
    linux/fs.h linux/dcache.h linux/mount.h linux/fdtable.h linux/seq_file.h linux/kernfs.h linux/kobject.h
    linux/module.h linux/pid.h linux/pid_namespace.h linux/idr.h linux/xarray.h linux/maple_tree.h
    linux/nsproxy.h linux/utsname.h linux/cred.h linux/cgroup.h linux/percpu.h linux/vmalloc.h
    linux/dev_printk.h linux/printk.h linux/tty.h linux/serial_core.h linux/serial_8250.h linux/virtio_console.h
    linux/bpf.h linux/filter.h linux/jump_label.h linux/static_call.h linux/static_call_types.h linux/ftrace.h
    linux/kprobes.h linux/perf_event.h linux/interrupt.h linux/irq.h linux/irqdesc.h linux/syscalls.h linux/security.h
    linux/lsm_hooks.h linux/netfilter.h linux/netdevice.h linux/net.h linux/un.h net/sock.h net/inet_sock.h
    net/af_unix.h net/tcp.h net/net_namespace.h asm/desc.h asm/pgtable.h asm/alternative.h asm/text-patching.h
    fs/mount.h fs/proc/internal.h kernel/module/internal.h kernel/printk/printk_ringbuffer.h
    kernel/sched/sched.h mm/slab.h
    # Disks and their requests in flight, the namespaces, vsock sockets.
    linux/blkdev.h linux/blk-mq.h block/blk.h linux/ipc_namespace.h linux/time_namespace.h net/af_vsock.h linux/fs_struct.h
)

# $@: the headers to include.
compile() {
    {
        echo '// SPDX-License-Identifier: GPL-2.0-only'
        echo '/* Compiled for its debug information only; never linked, never loaded. */'
        for header in "$@"; do
            case "$header" in
                linux/*|net/*|asm/*) echo "#include <$header>" ;;
                *) echo "#include \"$header\"" ;;
            esac
        done
    } >kernel/underglass_types.c
    make -s kernel/underglass_types.o \
        KCFLAGS="-g -gdwarf-5 -fno-eliminate-unused-debug-types -I$PWD" 2>compile.log
}

if ! compile "${headers[@]}"; then
    grep -m5 -E 'error' compile.log || true
    echo "not all headers compile together: adding them one at a time"
    good=()
    for header in "${headers[@]}"; do
        if compile "${good[@]}" "$header"; then
            good+=("$header")
        else
            echo "left out $header: $(grep -m1 error compile.log | cut -c1-200)"
        fi
    done
    compile "${good[@]}"
fi
ls -l kernel/underglass_types.o
