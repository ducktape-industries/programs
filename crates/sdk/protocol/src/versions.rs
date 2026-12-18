//! A protocol crate's build: its `versions/NNN.schema` records, oldest first, written into
//! `OUT_DIR/versions.rs` as `RECORDS` and `VERSIONS` (each record's sha256), and the next record's
//! name; each crate's own test holds the records to its types with `founding::protocol`.
use std::fs;
use std::path::{Path, PathBuf};

use crate::version_of;

pub fn records(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut records: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "schema")
        })
        .collect();
    records.sort();
    Ok(records)
}

pub fn write(dir: &Path, out: &Path) -> Result<(), String> {
    let mut included = String::new();
    let mut versions = String::new();
    for path in records(dir)? {
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        included.push_str(&format!(
            "    include_bytes!({:?}),\n",
            path.display().to_string()
        ));
        versions.push_str(&format!("    {:?},\n", version_of(&bytes)));
        println!("cargo::rerun-if-changed={}", path.display());
    }
    println!("cargo::rerun-if-changed={}", dir.display());
    let text = format!(
        "pub const RECORDS: &[&[u8]] = &[\n{included}];\npub const VERSIONS: &[[u8; 32]] = &[\n{versions}];\n"
    );
    fs::write(out.join("versions.rs"), text).map_err(|error| format!("versions.rs: {error}"))
}

pub fn next_name(dir: &Path) -> Result<PathBuf, String> {
    let count = records(dir)?.len();
    Ok(dir.join(format!("{:03}.schema", count + 1)))
}
