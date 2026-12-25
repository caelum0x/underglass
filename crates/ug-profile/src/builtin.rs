//! The profiles in the repository's `profiles/` directory, built in.

use crate::error::ProfileError;
use crate::profile::Profile;

include!(concat!(env!("OUT_DIR"), "/builtin.rs"));

/// Every profile this program was built with.
pub fn builtin() -> Result<Vec<Profile>, ProfileError> {
    BUILTIN.iter().map(|bytes| Profile::load(*bytes)).collect()
}
