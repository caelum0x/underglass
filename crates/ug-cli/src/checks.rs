//! The detection checks built into this program. The daemon and `scan` run what
//! this list holds: a crate of checks is added here and nowhere else.

use ug_kernel::Check;

pub fn all() -> Vec<Box<dyn Check>> {
    Vec::new()
}

pub fn names() -> Vec<String> {
    all().iter().map(|check| check.name().to_owned()).collect()
}
