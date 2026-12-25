//! `underglass NAME …` starts `underglass-NAME …`, the way git does: a part of
//! Underglass ships its commands without this program knowing them.

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use super::Result;

pub fn run(words: &[String], profiles: &[PathBuf], json: bool) -> Result {
    let (name, rest) = words.split_first().ok_or("no command")?;
    if name.contains('/') {
        return Err(format!("no command {name}").into());
    }
    let program = format!("underglass-{name}");
    let beside = std::env::current_exe()?.with_file_name(&program);
    if !beside.is_file() {
        return Err(format!("no command {name}: there is no {}", beside.display()).into());
    }
    let mut command = Command::new(beside);
    command.args(rest);
    for profile in profiles {
        command.arg("--profile").arg(profile);
    }
    if json {
        command.arg("--json");
    }
    // Only returns when the program could not be started.
    Err(command.exec().into())
}
