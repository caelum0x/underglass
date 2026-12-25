use std::fs::{self, File};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use serde::Serialize;
use ug_profile::Profile;
use ug_session::Session;

use super::Result;
use crate::output;

#[derive(Subcommand)]
pub enum Command {
    /// From a kernel image, BTF of the same configuration and the configuration.
    Make {
        /// The `bzImage` the machines boot, or its `vmlinux`.
        #[arg(long)]
        image: PathBuf,
        /// BTF, raw or in an ELF file.
        #[arg(long)]
        types: PathBuf,
        /// The kernel's `.config`.
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// The profiles at hand.
    Show,
}

#[derive(Serialize)]
struct Shown {
    id: String,
    release: String,
    image_sha256: String,
    symbols: usize,
    structures: usize,
}

impl Shown {
    fn of(profile: &Profile) -> Self {
        Self {
            id: profile.id(),
            release: profile.release.clone(),
            image_sha256: profile.image_sha256.clone(),
            symbols: profile.symbols.len(),
            structures: profile.types.structs.len(),
        }
    }
}

fn read(path: &Path) -> std::result::Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn print(profiles: &[Shown], json: bool) -> Result {
    if json {
        return output::json(&profiles);
    }
    let rows: Vec<Vec<String>> = profiles
        .iter()
        .map(|p| {
            vec![
                p.id.clone(),
                p.symbols.to_string(),
                p.structures.to_string(),
                p.image_sha256.clone(),
            ]
        })
        .collect();
    output::table(&["PROFILE", "SYMBOLS", "STRUCTURES", "IMAGE SHA256"], &rows)
}

pub fn run(command: Command, given: &[PathBuf], json: bool) -> Result {
    match command {
        Command::Make {
            image,
            types,
            config,
            out,
        } => {
            let config = String::from_utf8_lossy(&read(&config)?).into_owned();
            let profile = ug_profile::make(&read(&image)?, &read(&types)?, &config)?;
            profile.save(File::create(&out)?)?;
            print(&[Shown::of(&profile)], json)
        }
        Command::Show => {
            let session = Session::new(given)?;
            let shown: Vec<Shown> = session.profiles().iter().map(|p| Shown::of(p)).collect();
            print(&shown, json)
        }
    }
}
