//! Lists `profiles/*.ugp` for the program to carry.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let profiles = here.join("../../profiles");
    println!("cargo:rerun-if-changed={}", profiles.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&profiles)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "ugp"))
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|path| format!("    include_bytes!({:?}),\n", path.display().to_string()))
        .collect();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it")).join("builtin.rs");
    fs::write(out, format!("static BUILTIN: &[&[u8]] = &[\n{list}];\n")).expect("OUT_DIR is ours");
}
