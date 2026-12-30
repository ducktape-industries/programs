//! How this repository builds its tests: a crate's files under tests/ are one program, its
//! tests/main.rs, because each program links anew all the crate stands on. One that needs a process
//! of its own, or that a tool runs by name, is a `[[test]]` of the manifest. Cargo builds only what a
//! manifest names there, so a file named nowhere, and a doc test of a crate that says it has none,
//! would never run and nobody would hear. A library that says `test = false` over tests in its source has
//! them built by another crate, whose `[[test]]` is that library's source. founding links every program,
//! so no other crate's tests link it: they would be built again for a change to any of them.
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::views::folders_in;

pub fn crates_under(folder: &Path) -> Vec<PathBuf> {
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

fn sources_under(folder: &Path) -> Vec<PathBuf> {
    let mut sources = sources_in(folder);
    sources.extend(folders_in(folder).iter().flat_map(|it| sources_under(it)));
    sources
}

fn programs_of(folder: &Path) -> Vec<PathBuf> {
    let manifest = manifest_of(folder);
    let tests = manifest.get("test").and_then(Value::as_array);
    let paths = tests.into_iter().flatten();
    let paths = paths.filter_map(|test| test.get("path")?.as_str());
    paths.map(|path| folder.join(path)).collect()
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
    let programs = programs_of(folder);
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
    let sources = sources_under(&folder.join("src")).into_iter();
    sources
        .filter(|file| {
            let source = fs::read_to_string(file).unwrap();
            let lines = source.lines().map(str::trim_start);
            let mut docs = lines.filter(|line| line.starts_with("///") || line.starts_with("//!"));
            docs.any(|line| line.contains("```"))
        })
        .collect()
}

fn leaves_its_tests_out(folder: &Path) -> bool {
    let manifest = manifest_of(folder);
    let test = manifest.get("lib").and_then(|lib| lib.get("test"));
    let holds_one = |file: &PathBuf| {
        let source = fs::read_to_string(file).unwrap();
        source.lines().any(|line| line.trim() == "#[test]")
    };
    test == Some(&Value::Boolean(false)) && sources_under(&folder.join("src")).iter().any(holds_one)
}

fn builds_its_tests_with_founding(folder: &Path) -> bool {
    let manifest = manifest_of(folder);
    let link = |section: &str| manifest.get(section)?.get("founding");
    let is_optional = |link: &Value| link.get("optional") == Some(&Value::Boolean(true));
    let links = ["dependencies", "dev-dependencies", "build-dependencies"].map(link);
    links.into_iter().flatten().any(|link| !is_optional(link))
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

#[test]
fn a_library_that_leaves_its_tests_out_has_them_built_by_another_crate() {
    let crates = every_crate();
    let built = crates.iter().flat_map(|it| programs_of(it));
    let built: Vec<PathBuf> = built.map(|it| it.canonicalize().unwrap()).collect();
    let library = |folder: &PathBuf| folder.join("src/lib.rs").canonicalize().unwrap();
    let left_out = crates.iter().filter(|it| leaves_its_tests_out(it));
    let unrun: Vec<&PathBuf> = left_out
        .filter(|it| !built.contains(&library(it)))
        .collect();
    let none: Vec<&PathBuf> = Vec::new();
    assert_eq!(
        unrun, none,
        "its `[lib]` says `test = false` and its source holds tests"
    );
}

#[test]
fn no_crates_tests_are_built_with_every_program() {
    let crates = every_crate().into_iter();
    let built_with_all: Vec<PathBuf> = crates
        .filter(|it| builds_its_tests_with_founding(it))
        .collect();
    let none: Vec<PathBuf> = Vec::new();
    assert_eq!(
        built_with_all, none,
        "it links founding: what an example needs of it is an optional dependency its feature `examples` takes"
    );
}
