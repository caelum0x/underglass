//! `underglass install` and `uninstall`. What is put in place is written down
//! with its hash; only what is written down is ever taken away, and a file that
//! somebody else put there is not overwritten.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Program;

use clap::{Args, Command};
use clap_complete::Shell;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ug_daemon::state::replace;

use super::{Context, Exit, Result, config::COMMENTED, shell};
use crate::output::{self, line};

const UNIT: &str = include_str!("../../../../packaging/underglass.service");
const UNIT_FILE: &str = "/etc/systemd/system/underglass.service";
const CONFIG_FILE: &str = "/etc/underglass/config.toml";
const STATE: &str = "/var/lib/underglass";
const MANIFEST: &str = "/var/lib/underglass/installed.json";

#[derive(Args)]
pub struct Arguments {
    /// Install below this folder instead of /, to make a package; nothing is started.
    #[arg(long, default_value = "/")]
    root: PathBuf,
    #[arg(long, default_value = "/usr/local")]
    prefix: PathBuf,
    /// Put everything in place and do not start the service.
    #[arg(long)]
    no_start: bool,
    /// Overwrite files that an earlier install did not write.
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
pub struct Removal {
    #[arg(long, default_value = "/")]
    root: PathBuf,
    /// Also the configuration and what the daemon remembers.
    #[arg(long)]
    purge: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Manifest {
    version: String,
    /// Installed path to the SHA-256 of what was written.
    files: BTreeMap<PathBuf, String>,
    /// The configuration was written by the install, not found there.
    made_config: bool,
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `path` below the folder that stands for /.
fn under(root: &Path, path: &Path) -> PathBuf {
    root.join(path.strip_prefix("/").unwrap_or(path))
}

fn read_manifest(root: &Path) -> std::result::Result<Option<Manifest>, String> {
    let path = under(root, Path::new(MANIFEST));
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// This program, to be named `underglass`, and the ones shipped beside it
/// (`underglass-NAME`), each with the name it is installed under.
fn programs() -> std::io::Result<Vec<(PathBuf, String)>> {
    let myself = std::env::current_exe()?;
    let mut found = vec![(myself.clone(), "underglass".to_owned())];
    if let Some(folder) = myself.parent() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            // Build folders hold `underglass-NAME.d` notes beside the programs.
            if name.starts_with("underglass-") && !name.contains('.') && path.is_file() {
                let name = name.to_owned();
                found.push((path, name));
            }
        }
    }
    Ok(found)
}

struct File {
    path: PathBuf,
    bytes: Vec<u8>,
    mode: u32,
}

fn wanted(arguments: &Arguments, command: &Command) -> std::io::Result<Vec<File>> {
    let prefix = &arguments.prefix;
    let file = |path: PathBuf, bytes: Vec<u8>, mode| File { path, bytes, mode };
    let mut files = Vec::new();
    for (program, name) in programs()? {
        files.push(file(
            prefix.join("bin").join(name),
            fs::read(&program)?,
            0o755,
        ));
    }
    let binary = prefix.join("bin/underglass");
    let unit = UNIT
        .replace("@BIN@", &binary.display().to_string())
        .replace("@CONFIG@", CONFIG_FILE);
    files.push(file(UNIT_FILE.into(), unit.into_bytes(), 0o644));
    for (shell, path) in [
        (Shell::Bash, "share/bash-completion/completions/underglass"),
        (Shell::Zsh, "share/zsh/site-functions/_underglass"),
        (
            Shell::Fish,
            "share/fish/vendor_completions.d/underglass.fish",
        ),
    ] {
        files.push(file(
            prefix.join(path),
            shell::script(shell, command),
            0o644,
        ));
    }
    for (name, page) in shell::pages(command)? {
        files.push(file(prefix.join("share/man/man1").join(name), page, 0o644));
    }
    Ok(files)
}

fn systemctl(words: &[&str]) -> std::result::Result<(), String> {
    let status = Program::new("systemctl")
        .args(words)
        .status()
        .map_err(|e| format!("systemctl: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("systemctl {} ended with {status}", words.join(" ")))
    }
}

fn put(path: &Path, bytes: &[u8], mode: u32) -> std::result::Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    replace(path, bytes, mode).map_err(failed)
}

pub fn install(context: &Context<'_>, arguments: &Arguments, command: &Command) -> Result {
    let root = &arguments.root;
    let live = root == Path::new("/");
    let before = read_manifest(root)?.unwrap_or_default();
    let files = wanted(arguments, command)?;
    // Looked at all before the first is written: half an install helps nobody.
    let foreign: Vec<String> = files
        .iter()
        .filter(|f| under(root, &f.path).exists() && !before.files.contains_key(&f.path))
        .map(|f| f.path.display().to_string())
        .collect();
    if !foreign.is_empty() && !arguments.force {
        return Err(format!(
            "these files are there and no install of underglass wrote them: {}; --force overwrites them",
            foreign.join(", ")
        )
        .into());
    }
    let mut manifest = Manifest {
        version: env!("CARGO_PKG_VERSION").into(),
        files: BTreeMap::new(),
        made_config: before.made_config,
    };
    let record = under(root, Path::new(MANIFEST));
    for file in &files {
        put(&under(root, &file.path), &file.bytes, file.mode)?;
        manifest.files.insert(file.path.clone(), hash(&file.bytes));
        // After each file, so that a stopped install can still be taken away.
        put(&record, &serde_json::to_vec_pretty(&manifest)?, 0o600)?;
    }
    let settings = under(root, Path::new(CONFIG_FILE));
    if !settings.exists() {
        put(&settings, COMMENTED.as_bytes(), 0o644)?;
        manifest.made_config = true;
        put(&record, &serde_json::to_vec_pretty(&manifest)?, 0o600)?;
    }
    let start = live && !arguments.no_start;
    if live {
        systemctl(&["daemon-reload"])?;
    }
    if start {
        systemctl(&["enable", "underglass"])?;
        systemctl(&["restart", "underglass"])?;
    }
    if context.json {
        output::json(
            &serde_json::json!({ "installed": manifest.files.keys().collect::<Vec<_>>(), "started": start }),
        )?;
    } else {
        line(&format!(
            "installed {} files below {}{}",
            manifest.files.len(),
            root.display(),
            if start {
                " and started underglass.service"
            } else {
                "; the service was not started"
            }
        ))?;
    }
    Ok(Exit::Clean)
}

pub fn uninstall(context: &Context<'_>, removal: &Removal) -> Result {
    let root = &removal.root;
    let live = root == Path::new("/");
    let manifest = read_manifest(root)?
        .ok_or("no install of underglass is written down here: nothing is removed")?;
    let has_unit = manifest.files.contains_key(Path::new(UNIT_FILE));
    if live && has_unit {
        systemctl(&["disable", "--now", "underglass"])?;
    }
    let mut removed = Vec::new();
    // A file somebody changed since the install is theirs now.
    let mut kept = Vec::new();
    let mut paths = Vec::new();
    for (path, written) in &manifest.files {
        match fs::read(under(root, path)) {
            Ok(bytes) if hash(&bytes) != *written && !removal.purge => kept.push(path.clone()),
            _ => paths.push(path.clone()),
        }
    }
    if removal.purge {
        if manifest.made_config {
            paths.push(CONFIG_FILE.into());
        }
        paths.push(Path::new(STATE).join("state.json"));
        paths.push(Path::new(STATE).join("metrics.prom"));
    }
    paths.push(MANIFEST.into());
    for path in paths {
        match fs::remove_file(under(root, &path)) {
            Ok(()) => removed.push(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", path.display()).into()),
        }
    }
    if removal.purge {
        for folder in ["/etc/underglass", STATE] {
            // Only when empty: what somebody else put there stays.
            let _ = fs::remove_dir(under(root, Path::new(folder)));
        }
    }
    if live {
        systemctl(&["daemon-reload"])?;
    }
    if context.json {
        output::json(&serde_json::json!({ "removed": removed, "kept": kept }))?;
    } else {
        line(&format!("removed {} files", removed.len()))?;
        for path in &kept {
            line(&format!(
                "kept {}: changed since the install (--purge removes it)",
                path.display()
            ))?;
        }
    }
    Ok(Exit::Clean)
}
