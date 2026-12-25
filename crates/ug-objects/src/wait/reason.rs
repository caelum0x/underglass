//! What a stack says a task is waiting for, in plain words. The functions it
//! sleeps in say it: a rule names the functions, and the first rule that fits
//! wins, the causes that stop a machine before the ones that rest it.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    Disk,
    SharedFiles,
    Memory,
    Lock,
    Device,
    Child,
    Timer,
    Events,
    Futex,
    Pipe,
    Socket,
    Terminal,
    Signal,
    /// A thread of the kernel with nothing to do.
    Idle,
    Running,
    Other,
}

/// The cause, the words for it, and functions that show it; a name ending in
/// `_` stands for every function beginning with it.
const RULES: &[(Cause, &str, &[&str])] = &[
    (
        Cause::Disk,
        "its disk to take what was written to it",
        &[
            "jbd2_log_wait_commit",
            "__jbd2_log_wait_commit",
            "jbd2_journal_commit_transaction",
            "folio_wait_writeback",
            "__filemap_fdatawait_range",
            "file_write_and_wait_range",
            "wb_wait_for_completion",
            "sync_inodes_sb",
            "ext4_sync_file",
            "ext4_sync_fs",
            "__sync_dirty_buffer",
            "blkdev_issue_flush",
        ],
    ),
    (
        Cause::Disk,
        "the host to confirm a flush of its persistent memory",
        &["virtio_pmem_flush", "async_pmem_flush", "nvdimm_flush"],
    ),
    (
        Cause::Disk,
        "its disk to answer",
        &[
            "submit_bio_wait",
            "__wait_on_buffer",
            "bit_wait_io",
            "blk_execute_rq",
            "__blkdev_direct_IO_simple",
            "blkdev_read_iter",
            "__iomap_dio_rw",
            "iomap_dio_rw",
            "blk_mq_get_tag",
            "rq_qos_wait",
        ],
    ),
    (
        Cause::Disk,
        "a page of a file to come from its disk",
        &[
            "folio_wait_bit_common",
            "__folio_lock",
            "__folio_lock_killable",
        ],
    ),
    (
        Cause::SharedFiles,
        "an answer from a shared file system",
        &["request_wait_answer", "fuse_", "virtio_fs_"],
    ),
    (
        Cause::Memory,
        "memory to be freed",
        &[
            "throttle_direct_reclaim",
            "__alloc_pages_slowpath",
            "mem_cgroup_handle_over_high",
            "reclaim_throttle",
            "balance_dirty_pages",
        ],
    ),
    (
        Cause::Lock,
        "a lock another task holds",
        &[
            "__mutex_lock",
            "rwsem_down_write_slowpath",
            "rwsem_down_read_slowpath",
            "percpu_down_write",
            "__percpu_down_read",
            "percpu_rwsem_wait",
            "__down_common",
        ],
    ),
    (
        Cause::Lock,
        "a file system another task is still mounting",
        &["super_lock", "grab_super"],
    ),
    (
        Cause::Child,
        "a child process to end",
        &["do_wait", "kernel_waitid"],
    ),
    (
        Cause::Child,
        "the child it started to take over",
        &["wait_for_vfork_done"],
    ),
    (
        Cause::Timer,
        "a timer it set itself",
        &[
            "do_nanosleep",
            "hrtimer_nanosleep",
            "common_nsleep",
            "msleep",
            "msleep_interruptible",
        ],
    ),
    (
        Cause::Events,
        "any of the things it watches to happen",
        &[
            "do_epoll_wait",
            "ep_poll",
            "do_sys_poll",
            "do_select",
            "core_sys_select",
        ],
    ),
    (
        Cause::Futex,
        "another thread of its program",
        &[
            "futex_wait",
            "__futex_wait",
            "futex_do_wait",
            "futex_wait_queue",
        ],
    ),
    (
        Cause::Pipe,
        "the other end of a pipe",
        &[
            "anon_pipe_read",
            "anon_pipe_write",
            "pipe_read",
            "pipe_write",
            "pipe_wait_readable",
        ],
    ),
    (Cause::Terminal, "input from its terminal", &["n_tty_read"]),
    (
        Cause::Socket,
        "something to arrive on a socket",
        &[
            "unix_stream_read_generic",
            "unix_accept",
            "inet_csk_accept",
            "sk_wait_data",
            "__skb_wait_for_more_packets",
            "vsock_",
            "tcp_recvmsg",
            "__skb_recv_datagram",
        ],
    ),
    (
        Cause::Signal,
        "a signal",
        &[
            "do_sigtimedwait",
            "__x64_sys_pause",
            "__do_sys_pause",
            "sigsuspend",
            "__x64_sys_rt_sigsuspend",
            "do_signal_stop",
        ],
    ),
    (
        Cause::Device,
        "a device or another part of the kernel to answer",
        &[
            "wait_for_completion",
            "wait_for_completion_state",
            "wait_for_completion_killable",
        ],
    ),
    (
        Cause::Idle,
        "work to do",
        &[
            "worker_thread",
            "rescuer_thread",
            "smpboot_thread_fn",
            "kthreadd",
            "rcu_gp_kthread",
            "rcu_tasks_kthread",
            "rcu_tasks_one_gp",
            "kswapd",
            "kcompactd",
            "kjournald2",
            "oom_reaper",
            "khugepaged",
            "ksm_scan_thread",
            "kauditd_thread",
            "devtmpfsd",
            "io_wq_worker",
            "irq_thread",
            "hwrng_fillfn",
            "scsi_error_handler",
            "watchdog",
        ],
    ),
];

fn matches(rule: &str, function: &str) -> bool {
    // A compiler appends `.constprop.0` and the like to what it specialises.
    let plain = function.split('.').next().unwrap_or(function);
    match rule.strip_suffix('_') {
        Some(_) => plain.starts_with(rule),
        None => plain == rule,
    }
}

/// The cause and its words for a task whose stack holds these functions.
pub fn reason(functions: &[&str]) -> (Cause, String) {
    for (cause, words, rules) in RULES {
        let shown = |function: &&str| rules.iter().any(|rule| matches(rule, function));
        if functions.iter().any(shown) {
            return (*cause, (*words).to_owned());
        }
    }
    // The innermost function that is not the scheduler's own way to sleep.
    let asleep = [
        "__schedule",
        "schedule",
        "schedule_timeout",
        "io_schedule",
        "schedule_preempt_disabled",
    ];
    match functions
        .iter()
        .find(|f| !asleep.iter().any(|s| matches(s, f)))
    {
        Some(function) => (Cause::Other, format!("something in {function}")),
        None => (Cause::Other, "something its stack does not show".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cause, reason};

    /// A wrong word here sends a person looking in the wrong place.
    #[test]
    fn a_stack_is_named_by_what_stops_it_not_by_how_it_got_there() {
        let sync = [
            "io_schedule",
            "folio_wait_bit_common",
            "folio_wait_writeback",
            "ksys_sync",
        ];
        assert_eq!(reason(&sync).0, Cause::Disk);
        assert_eq!(reason(&sync).1, "its disk to take what was written to it");
        assert_eq!(
            reason(&["schedule", "do_wait", "__do_sys_wait4"]).0,
            Cause::Child
        );
        assert_eq!(
            reason(&["schedule", "worker_thread", "kthread"]).0,
            Cause::Idle
        );
        // A worker that waits for its disk is not idle.
        assert_eq!(reason(&["submit_bio_wait", "worker_thread"]).0, Cause::Disk);
        let other = reason(&["__schedule", "schedule", "do_wait_for_common"]);
        assert_eq!(
            other,
            (Cause::Other, "something in do_wait_for_common".to_owned())
        );
        assert_eq!(reason(&["vsock_connectible_recvmsg"]).0, Cause::Socket);
    }
}
