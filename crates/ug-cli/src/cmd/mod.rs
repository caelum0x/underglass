//! One file per command.

pub mod console;
pub mod cost;
pub mod dump;
pub mod external;
pub mod info;
pub mod list;
pub mod log;
pub mod profile;

pub type Result = std::result::Result<(), Box<dyn std::error::Error>>;
