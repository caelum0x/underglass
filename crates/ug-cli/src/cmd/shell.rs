//! Completions and manual pages, both made from the command tree itself, so
//! they cannot describe a command that is not there.

use std::path::Path;

use clap::Command;
use clap_complete::Shell;

use super::{Exit, Result};
use crate::output;

pub fn script(shell: Shell, command: &Command) -> Vec<u8> {
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut command.clone(), "underglass", &mut script);
    script
}

fn page(command: Command) -> std::io::Result<Vec<u8>> {
    let mut page = Vec::new();
    clap_mangen::Man::new(command).render(&mut page)?;
    Ok(page)
}

/// `underglass.1` and one page for each command: `underglass-scan.1`.
pub fn pages(command: &Command) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let mut command = command.clone();
    command.build();
    let mut pages = vec![("underglass.1".to_owned(), page(command.clone())?)];
    for sub in command.get_subcommands() {
        if sub.is_hide_set() || sub.get_name() == "help" {
            continue;
        }
        let name = format!("underglass-{}", sub.get_name());
        let titled = sub
            .clone()
            .display_name(name.clone())
            .bin_name(name.clone());
        pages.push((format!("{name}.1"), page(titled)?));
    }
    Ok(pages)
}

pub fn completions(shell: Shell, command: &Command, json: bool) -> Result {
    let script = String::from_utf8(script(shell, command))?;
    if json {
        output::json(&serde_json::json!({ "shell": shell.to_string(), "script": script }))?;
    } else {
        output::line(script.trim_end())?;
    }
    Ok(Exit::Clean)
}

pub fn man(out: Option<&Path>, command: &Command, json: bool) -> Result {
    let pages = pages(command)?;
    let Some(folder) = out else {
        let first = pages
            .first()
            .map(|(_, page)| page.as_slice())
            .unwrap_or_default();
        let text = String::from_utf8_lossy(first);
        if json {
            output::json(&serde_json::json!({ "page": text }))?;
        } else {
            output::line(text.trim_end())?;
        }
        return Ok(Exit::Clean);
    };
    std::fs::create_dir_all(folder)?;
    let mut written = Vec::new();
    for (name, page) in &pages {
        let path = folder.join(name);
        std::fs::write(&path, page).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    if json {
        output::json(&written)?;
    } else {
        output::line(&format!("{} pages in {}", written.len(), folder.display()))?;
    }
    Ok(Exit::Clean)
}
