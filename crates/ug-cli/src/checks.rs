//! The detection checks built into this program. The daemon and `scan` run what
//! this list holds: a crate of checks is added here and nowhere else.

use ug_kernel::Check;

pub fn all() -> Vec<Box<dyn Check>> {
    // Hidden processes, hidden modules and code nobody owns.
    ug_objects::checks()
}

pub fn names() -> Vec<String> {
    all().iter().map(|check| check.name().to_owned()).collect()
}
