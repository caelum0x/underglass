//! `underglass config`: say what is wrong with a file, or what is in force.

use std::path::PathBuf;

use clap::Subcommand;
use ug_daemon::config::Config;

use super::{Context, Exit, Result};
use crate::output;

/// The file `install` writes: every setting with what it does.
pub const COMMENTED: &str = include_str!("../../../../packaging/config.toml");

#[derive(Subcommand)]
pub enum Command {
    /// Every problem of a configuration file at once; exits 3 if there is one.
    Check { file: Option<PathBuf> },
    /// The settings in force, defaults included.
    Show,
    /// A file with every setting at its default, explained.
    Default,
}

pub fn run(context: &Context<'_>, command: &Command) -> Result {
    match command {
        Command::Check { file } => {
            let config = Config::load(file.as_deref().or(context.config))?;
            if context.json {
                output::json(&serde_json::json!({ "valid": true, "config": config }))?;
            } else {
                output::line("the configuration is sound")?;
            }
        }
        Command::Show => {
            let config = context.settings()?;
            if context.json {
                output::json(&config)?;
            } else {
                output::line(config.to_toml().trim_end())?;
            }
        }
        Command::Default => {
            if context.json {
                output::json(&Config::default())?;
            } else {
                output::line(COMMENTED.trim_end())?;
            }
        }
    }
    Ok(Exit::Clean)
}

#[cfg(test)]
mod tests {
    use ug_daemon::config::Config;

    #[test]
    fn the_installed_file_says_the_defaults_and_nothing_else() {
        let said = Config::parse(super::COMMENTED, "config.toml");
        assert_eq!(said.ok(), Some(Config::default()));
    }
}
