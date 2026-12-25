//! The bits of `task_struct` that a reader needs (`include/linux/sched.h`).

pub const PF_EXITING: u64 = 0x4;
pub const PF_KTHREAD: u64 = 0x0020_0000;

pub const TASK_INTERRUPTIBLE: u64 = 0x1;
pub const TASK_UNINTERRUPTIBLE: u64 = 0x2;
pub const TASK_STOPPED: u64 = 0x4;
pub const TASK_TRACED: u64 = 0x8;
pub const EXIT_DEAD: u64 = 0x10;
pub const EXIT_ZOMBIE: u64 = 0x20;
pub const TASK_PARKED: u64 = 0x40;
pub const TASK_DEAD: u64 = 0x80;
pub const TASK_NOLOAD: u64 = 0x400;
pub const TASK_NEW: u64 = 0x800;
pub const TASK_RTLOCK_WAIT: u64 = 0x1000;
pub const TASK_FROZEN: u64 = 0x8000;

/// The letter `ps` shows for a task.
pub fn letter(state: u64, exit_state: u64) -> char {
    if exit_state & EXIT_ZOMBIE != 0 {
        'Z'
    } else if exit_state & EXIT_DEAD != 0 || state & TASK_DEAD != 0 {
        'X'
    } else if state & TASK_NOLOAD != 0 {
        'I'
    } else if state & TASK_INTERRUPTIBLE != 0 {
        'S'
    } else if state & (TASK_UNINTERRUPTIBLE | TASK_RTLOCK_WAIT | TASK_FROZEN) != 0 {
        'D'
    } else if state & TASK_STOPPED != 0 {
        'T'
    } else if state & TASK_TRACED != 0 {
        't'
    } else if state & TASK_PARKED != 0 {
        'P'
    } else {
        'R'
    }
}
