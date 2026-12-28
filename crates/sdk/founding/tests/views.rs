//! How this repository builds its views: each for speed, since a view draws again at every event and
//! its every instruction is a person's wait. The release profile alone builds for size.
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

pub fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths.filter(|path| path.is_dir()).collect()
}

fn slow_views(workspace: &Path, crates: &[PathBuf]) -> Vec<String> {
    let manifest = fs::read_to_string(workspace.join("Cargo.toml")).unwrap();
    let manifest: Table = toml::from_str(&manifest).unwrap();
    let release = &manifest["profile"]["release"];
    let level = |view: &str| {
        let own = release.get("package")?.get(view)?;
        own.get("opt-level").and_then(Value::as_integer)
    };
    let names = crates.iter().filter_map(|path| path.file_name()?.to_str());
    let views: Vec<&str> = names.filter(|name| name.ends_with("-view")).collect();
    assert!(!views.is_empty(), "no view in {}", workspace.display());
    let slow = views.into_iter().filter(|view| level(view) != Some(3));
    slow.map(str::to_owned).collect()
}

#[test]
fn every_view_is_built_for_speed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let groups = folders_in(&root.join("crates")).into_iter();
    let crates: Vec<PathBuf> = groups.flat_map(|group| folders_in(&group)).collect();
    let examples = root.join("examples");
    let mut slow = slow_views(&root, &crates);
    slow.extend(slow_views(&examples, &folders_in(&examples)));
    let none: Vec<String> = Vec::new();
    assert_eq!(
        slow, none,
        "each needs `opt-level = 3` under `[profile.release.package.<its name>]`"
    );
}
