//! One file per command.

pub mod config;
pub mod console;
pub mod cost;
pub mod daemon;
pub mod dump;
pub mod external;
pub mod info;
pub mod install;
pub mod list;
pub mod log;
pub mod metrics;
pub mod profile;
pub mod quarantine;
pub mod sandbox;
pub mod scan;
pub mod shell;
pub mod show;
pub mod top;
pub mod watch;

use std::path::{Path, PathBuf};

use ug_daemon::client::Client;
use ug_daemon::config::Config;

pub use crate::exit::Exit;

pub type Result = std::result::Result<Exit, Box<dyn std::error::Error>>;

/// The flags every command may be given.
pub struct Context<'a> {
    pub profiles: &'a [PathBuf],
    pub config: Option<&'a Path>,
    pub socket: Option<&'a Path>,
    pub json: bool,
}

impl Context<'_> {
    pub fn settings(&self) -> std::result::Result<Config, ug_daemon::config::ConfigError> {
        let mut config = Config::load(self.config)?;
        if let Some(socket) = self.socket {
            config.daemon.socket = socket.to_path_buf();
        }
        Ok(config)
    }

    /// The daemon on the socket that was given or configured.
    pub fn daemon(&self) -> std::result::Result<Client, Box<dyn std::error::Error>> {
        Ok(Client::connect(&self.settings()?.daemon.socket)?)
    }
}

/// An answer of another kind than was asked for.
pub fn unexpected() -> Box<dyn std::error::Error> {
    "the daemon answered something else than was asked".into()
}
