//! What the daemon gives up once it holds the device and its socket. The
//! filter lets through the system calls it works with and, of all the ioctls
//! there are, the three that read. With it in place the daemon cannot change a
//! machine, open a network connection or start a program, whatever reaches it.

/// One thing tried behind the filter.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Probe {
    pub what: &'static str,
    /// What should happen, and did it.
    pub holds: bool,
    pub got: String,
}

#[cfg(target_os = "linux")]
pub use linux::{lock_down, probe};

/// There is no filter on this system; the daemon says so instead of claiming one.
#[cfg(not(target_os = "linux"))]
pub fn lock_down() -> Result<String, String> {
    Ok("none: system call filters are Linux only".into())
}

#[cfg(not(target_os = "linux"))]
pub fn probe(_device: &std::path::Path) -> Result<Vec<Probe>, String> {
    Err("system call filters are Linux only".into())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::path::Path;

    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
        SeccompRule, TargetArch, apply_filter_all_threads,
    };
    use ug_abi::{HOLDS, READ, REGIONS};

    use super::Probe;

    /// What threads, memory, files, clocks and the socket need.
    const CALLS: &[libc::c_long] = &[
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_pread64,
        libc::SYS_pwrite64,
        libc::SYS_openat,
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_newfstatat,
        libc::SYS_statx,
        libc::SYS_lseek,
        libc::SYS_fsync,
        libc::SYS_fdatasync,
        libc::SYS_ftruncate,
        libc::SYS_fchmod,
        libc::SYS_renameat2,
        libc::SYS_renameat,
        libc::SYS_unlinkat,
        libc::SYS_mkdirat,
        libc::SYS_getdents64,
        libc::SYS_fcntl,
        libc::SYS_mmap,
        libc::SYS_mremap,
        libc::SYS_munmap,
        libc::SYS_mprotect,
        libc::SYS_madvise,
        libc::SYS_brk,
        libc::SYS_futex,
        libc::SYS_clone,
        libc::SYS_clone3,
        libc::SYS_exit,
        libc::SYS_exit_group,
        libc::SYS_set_robust_list,
        libc::SYS_rseq,
        libc::SYS_sched_getaffinity,
        libc::SYS_sched_yield,
        libc::SYS_prctl,
        libc::SYS_gettid,
        libc::SYS_getpid,
        libc::SYS_tgkill,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_rt_sigtimedwait,
        libc::SYS_sigaltstack,
        libc::SYS_restart_syscall,
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_gettimeofday,
        libc::SYS_getrandom,
        libc::SYS_membarrier,
        libc::SYS_ppoll,
        // The socket, bound before: no socket() and no connect() here.
        libc::SYS_accept4,
        libc::SYS_recvfrom,
        libc::SYS_sendto,
        libc::SYS_shutdown,
        libc::SYS_setsockopt,
        libc::SYS_getsockopt,
        libc::SYS_getsockname,
        libc::SYS_getpeername,
    ];

    /// The calls x86-64 still has beside the newer forms above.
    #[cfg(target_arch = "x86_64")]
    const OLDER: &[libc::c_long] = &[
        libc::SYS_poll,
        libc::SYS_rename,
        libc::SYS_unlink,
        libc::SYS_mkdir,
        libc::SYS_stat,
        libc::SYS_lstat,
    ];
    #[cfg(not(target_arch = "x86_64"))]
    const OLDER: &[libc::c_long] = &[];

    fn filter() -> Result<BpfProgram, seccompiler::BackendError> {
        let mut rules: BTreeMap<i64, Vec<SeccompRule>> = CALLS
            .iter()
            .chain(OLDER)
            .map(|call| (*call, Vec::new()))
            .collect();
        let only = |request: u32| {
            SeccompRule::new(vec![SeccompCondition::new(
                1,
                SeccompCmpArgLen::Dword,
                SeccompCmpOp::Eq,
                u64::from(request),
            )?])
        };
        rules.insert(
            libc::SYS_ioctl,
            vec![only(REGIONS)?, only(HOLDS)?, only(READ)?],
        );
        let arch: TargetArch = std::env::consts::ARCH.try_into()?;
        SeccompFilter::new(
            rules,
            SeccompAction::Errno(libc::EPERM as u32),
            SeccompAction::Allow,
            arch,
        )?
        .try_into()
    }

    /// No core files and no tracing by others: this process's memory holds
    /// pages of every machine.
    fn close_up() -> io::Result<()> {
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: both calls read their arguments only.
        let done = unsafe {
            libc::setrlimit(libc::RLIMIT_CORE, &none) == 0
                && libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0
        };
        if done {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Puts the filter on every thread. It cannot be taken off again.
    pub fn lock_down() -> Result<String, String> {
        close_up().map_err(|e| format!("cannot turn off core files: {e}"))?;
        let program = filter().map_err(|e| format!("the system call filter: {e}"))?;
        apply_filter_all_threads(&program)
            .map_err(|e| format!("the system call filter was not taken: {e}"))?;
        Ok(format!(
            "seccomp: {} system calls, 3 ioctls, all else refused",
            CALLS.len() + OLDER.len()
        ))
    }

    fn refused(result: libc::c_long) -> (bool, String) {
        if result >= 0 {
            return (false, "it was let through".into());
        }
        let error = io::Error::last_os_error();
        (error.raw_os_error() == Some(libc::EPERM), error.to_string())
    }

    /// `held`, the module's count of the pages it holds. It only reads; it is
    /// tried because it is not one of the three.
    const HELD: u32 = (3 << 30) | (40 << 16) | ((b'x' as u32) << 8) | 12;

    /// Locks this process down and tries what must and must not work. The
    /// program is of no further use afterwards: end it.
    pub fn probe(device: &Path) -> Result<Vec<Probe>, String> {
        let device = File::options().read(true).write(true).open(device).ok();
        let mut pipe = [0i32; 2];
        // SAFETY: room for two descriptors.
        if unsafe { libc::pipe(pipe.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        lock_down()?;
        let mut probes = Vec::new();
        let mut tried = |what, (holds, got): (bool, String)| {
            probes.push(Probe { what, holds, got });
        };
        if let Some(device) = &device {
            let fd = device.as_raw_fd();
            let mut regions = [0u64; 5];
            // SAFETY: the layout of `regions` with no room for entries.
            let listed = unsafe { libc::ioctl(fd, REGIONS as libc::Ioctl, regions.as_mut_ptr()) };
            let got = io::Error::last_os_error().to_string();
            let got = if listed == 0 { "it works".into() } else { got };
            tried("the ioctl that lists machines works", (listed == 0, got));
            let mut held = [0u64; 5];
            // SAFETY: the layout of `held`, five words.
            let other = unsafe { libc::ioctl(fd, HELD as libc::Ioctl, held.as_mut_ptr()) };
            tried(
                "any other ioctl of the module is refused",
                refused(other.into()),
            );
        }
        let mut waiting = 0i32;
        // SAFETY: room for one number.
        let count = unsafe { libc::ioctl(pipe[0], libc::FIONREAD as libc::Ioctl, &mut waiting) };
        tried("an ioctl of another kind is refused", refused(count.into()));
        // SAFETY: no pointer is passed.
        let inet = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
        tried("a network socket is refused", refused(inet.into()));
        // SAFETY: no pointer is passed.
        let unix = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
        tried("a new unix socket is refused", refused(unix.into()));
        // SAFETY: no pointer is passed.
        let traced = unsafe { libc::ptrace(libc::PTRACE_TRACEME) };
        tried("being traced is refused", refused(traced));
        let program = c"/bin/true";
        let words = [program.as_ptr(), std::ptr::null()];
        // SAFETY: a null-terminated array of strings. It returns only when refused.
        let ran = unsafe { libc::execv(program.as_ptr(), words.as_ptr()) };
        tried("starting a program is refused", refused(ran.into()));
        Ok(probes)
    }
}
