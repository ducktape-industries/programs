//! How this repository builds its views, each for speed, since a view draws again at every event and
//! its every instruction is a person's wait.
use std::fs;
use std::path::Path;

use checkout::Crate;
use toml::{Table, Value};

fn slow_views(workspace: &Path, crates: Vec<Crate>) -> Vec<String> {
    let manifest = fs::read_to_string(workspace.join("Cargo.toml")).unwrap();
    let manifest: Table = toml::from_str(&manifest).unwrap();
    let release = &manifest["profile"]["release"];
    let level = |view: &str| {
        let own = release.get("package")?.get(view)?;
        own.get("opt-level").and_then(Value::as_integer)
    };
    let views = crates.into_iter().filter(|it| it.is_view());
    let views: Vec<String> = views.map(|it| it.name).collect();
    assert!(!views.is_empty(), "no view in {}", workspace.display());
    let slow = views.into_iter().filter(|view| level(view) != Some(3));
    slow.collect()
}

#[test]
fn every_view_is_built_for_speed() {
    let root = checkout::root();
    let examples = root.join("examples");
    let mut slow = slow_views(&root, checkout::crates());
    slow.extend(slow_views(&examples, checkout::crates_under(&examples)));
    let none: Vec<String> = Vec::new();
    assert_eq!(
        slow, none,
        "each needs `opt-level = 3` under `[profile.release.package.<its name>]`"
    );
}
