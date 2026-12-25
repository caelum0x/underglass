//! What every command does first: take the profiles, open the target, find
//! its kernel. A command of another crate starts here too.

mod error;
mod session;
mod target;

pub use error::SessionError;
pub use session::Session;
pub use target::Target;
