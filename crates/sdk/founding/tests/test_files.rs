//! How this repository builds its tests: a crate's files under tests/ are one program, its
//! tests/main.rs, because each program links anew all the crate stands on. One that needs a process
//! of its own, or that a tool runs by name, is a `[[test]]` of the manifest. Cargo builds only what a
//! manifest names there, so a file named nowhere, and a doc test of a crate that says it has none,
//! would never run and nobody would hear.
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::views::folders_in;

fn crates_under(folder: &Path) -> Vec<PathBuf> {
    let vendored = folder.ends_with("crates/vendor");
    if vendored {
        return Vec::new();
    }
    let within = folders_in(folder).into_iter().filter(|within| {
        let name = within.file_name().and_then(|name| name.to_str());
        !matches!(name, Some("src" | "tests" | "target"))
    });
    let mut crates: Vec<PathBuf> = within.flat_map(|within| crates_under(&within)).collect();
    if folder.join("Cargo.toml").is_file() {
        crates.push(folder.to_owned());
    }
    crates
}

fn manifest_of(folder: &Path) -> Table {
    toml::from_str(&fs::read_to_string(folder.join("Cargo.toml")).unwrap()).unwrap()
}

fn sources_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let paths = entries.map(|entry| entry.unwrap().path());
    paths
        .filter(|path| path.extension().is_some_and(|end| end == "rs"))
        .collect()
}

fn unrun(folder: &Path) -> Vec<PathBuf> {
    let files = sources_in(&folder.join("tests"));
    if files.len() < 2 {
        return Vec::new();
    }
    let manifest = manifest_of(folder);
    let is_found = manifest["package"].get("autotests") != Some(&Value::Boolean(false));
    if is_found {
        return files;
    }
    let tests = manifest["test"].as_array().unwrap();
    let programs = tests.iter().filter_map(|test| test.get("path")?.as_str());
    let programs: Vec<PathBuf> = programs.map(|path| folder.join(path)).collect();
    let main = fs::read_to_string(folder.join("tests/main.rs")).unwrap_or_default();
    let named = |file: &PathBuf| {
        let name = file.file_stem().unwrap().to_str().unwrap();
        main.lines().any(|line| line == format!("mod {name};"))
    };
    let files = files.into_iter();
    files
        .filter(|file| !programs.contains(file) && !named(file))
        .collect()
}

fn unread(folder: &Path) -> Vec<PathBuf> {
    let manifest = manifest_of(folder);
    let doctest = manifest.get("lib").and_then(|lib| lib.get("doctest"));
    if doctest != Some(&Value::Boolean(false)) {
        return Vec::new();
    }
    let (mut unread, mut folders) = (Vec::new(), vec![folder.join("src")]);
    while let Some(folder) = folders.pop() {
        unread.extend(sources_in(&folder).into_iter().filter(|file| {
            let source = fs::read_to_string(file).unwrap();
            let lines = source.lines().map(str::trim_start);
            let mut docs = lines.filter(|line| line.starts_with("///") || line.starts_with("//!"));
            docs.any(|line| line.contains("```"))
        }));
        folders.extend(folders_in(&folder));
    }
    unread
}

fn every_crate() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates");
    let crates = crates_under(&root);
    assert!(crates.contains(&root.join("sdk/founding")));
    crates
}

#[test]
fn a_crate_whose_docs_hold_code_has_it_tested() {
    let unread: Vec<PathBuf> = every_crate().iter().flat_map(|it| unread(it)).collect();
    let none: Vec<PathBuf> = Vec::new();
    assert_eq!(unread, none, "its crate says `doctest = false`");
}

#[test]
fn every_test_file_is_built_and_beside_the_others_of_its_crate() {
    let unrun: Vec<PathBuf> = every_crate().iter().flat_map(|it| unrun(it)).collect();
    let none: Vec<PathBuf> = Vec::new();
    assert_eq!(
        unrun, none,
        "each needs a `mod` in its crate's tests/main.rs, and the crate `autotests = false` with that file as a `[[test]]`"
    );
}
