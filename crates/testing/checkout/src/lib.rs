//! The crates of this checkout, for the tests that hold all of them to one rule. What a crate is stands in its
//! Cargo.toml. A test that takes a folder's name for it finds nothing once the folder moves, and passes.
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

pub struct Crate {
    pub name: String,
    pub folder: PathBuf,
    /// Whether it ships as a view of its own.
    pub ships: bool,
    /// The program in whose code it does.
    pub rides: Option<String>,
}

impl Crate {
    /// Whether it draws: a screen, or what several screens draw with.
    pub fn is_view(&self) -> bool {
        self.name == "view" || self.name.ends_with("-view")
    }
}

/// The checkout itself, whose folder holds the workspace's Cargo.toml.
pub fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.canonicalize().unwrap()
}

/// Every crate of the workspace, but for the vendored ones, whose rules are of those who wrote them.
pub fn crates() -> Vec<Crate> {
    crates_under(&root().join("crates"))
}

pub fn crates_under(folder: &Path) -> Vec<Crate> {
    if folder.ends_with("crates/vendor") {
        return Vec::new();
    }
    let within = fs::read_dir(folder).unwrap();
    let within = within.map(|entry| entry.unwrap().path());
    let within = within.filter(|within| {
        let name = within.file_name().and_then(|name| name.to_str());
        within.is_dir() && !matches!(name, Some("src" | "tests" | "target"))
    });
    let mut crates: Vec<Crate> = within.flat_map(|within| crates_under(&within)).collect();
    crates.extend(read(folder));
    crates
}

fn read(folder: &Path) -> Option<Crate> {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).ok()?;
    let manifest: Table = toml::from_str(&manifest).unwrap();
    let package = manifest.get("package")?;
    let ducktape = package.get("metadata").and_then(|it| it.get("ducktape"));
    let said = |key: &str| ducktape.and_then(|it| it.get(key));
    Some(Crate {
        name: package["name"].as_str().unwrap().to_owned(),
        folder: folder.to_owned(),
        ships: said("ships").and_then(Value::as_bool).unwrap_or_default(),
        rides: said("rides").and_then(Value::as_str).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn locked_here() -> BTreeSet<String> {
        let lock = fs::read_to_string(root().join("Cargo.lock")).unwrap();
        let lock: Table = toml::from_str(&lock).unwrap();
        let packages = lock["package"].as_array().unwrap().iter();
        let of_this_workspace = packages.filter(|it| it.get("source").is_none());
        let names = of_this_workspace.map(|it| it["name"].as_str().unwrap().to_owned());
        names.collect()
    }

    fn vendored() -> BTreeSet<String> {
        let folders = fs::read_dir(root().join("crates/vendor")).unwrap();
        let folders = folders.map(|folder| folder.unwrap().path());
        let crates = folders.filter(|it| it.is_dir());
        let crates = crates.flat_map(|it| crates_under(&it));
        crates.map(|it| it.name).collect()
    }

    #[test]
    fn every_crate_cargo_builds_here_is_found_wherever_it_stands() {
        let found: BTreeSet<String> = crates().into_iter().map(|it| it.name).collect();
        let ours: BTreeSet<String> = locked_here().difference(&vendored()).cloned().collect();
        assert_eq!(found, ours);
    }

    #[test]
    fn a_screen_is_known_for_one_by_its_package() {
        let screens = crates().into_iter().filter(|it| it.ships);
        let (views, others): (Vec<Crate>, Vec<Crate>) = screens.partition(Crate::is_view);
        let others: Vec<String> = others.into_iter().map(|it| it.name).collect();
        assert_eq!(others, [""; 0], "its package's name ends in `-view`");
        let names: Vec<&str> = views.iter().map(|it| it.name.as_str()).collect();
        for of_each_group in ["chat-view", "members-view"] {
            assert!(names.contains(&of_each_group), "{names:?}");
        }
    }
}
