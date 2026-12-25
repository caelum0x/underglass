//! The book on disk: written whole, to a new file, synced and renamed, so that
//! a crash leaves the old one or the new one and never a part of either.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::book::Book;

/// Raised when an old file can no longer be read.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Stored<B> {
    version: u32,
    book: B,
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    path.with_file_name(name)
}

/// Replaces `path` with `bytes` in one step, readable by its owner only.
pub fn replace(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let next = beside(path, ".next");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&next, path)?;
    if let Some(folder) = path.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

pub fn save(path: &Path, book: &Book) -> io::Result<()> {
    let stored = Stored {
        version: VERSION,
        book,
    };
    replace(path, &serde_json::to_vec(&stored)?, 0o600)
}

/// The book left by the run before, or an empty one and why.
pub fn load(path: &Path) -> io::Result<(Book, Option<String>)> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((Book::default(), None));
        }
        Err(error) => return Err(error),
    };
    let why = match serde_json::from_slice::<Stored<Book>>(&bytes) {
        Ok(stored) if stored.version == VERSION => return Ok((stored.book, None)),
        Ok(stored) => format!("it is of version {}", stored.version),
        Err(error) => error.to_string(),
    };
    // Kept for a person to look at; the daemon starts with nothing known.
    let aside = beside(path, ".unreadable");
    fs::rename(path, &aside)?;
    let told = format!(
        "{} could not be read ({why}); it is now {}",
        path.display(),
        aside.display()
    );
    Ok((Book::default(), Some(told)))
}
