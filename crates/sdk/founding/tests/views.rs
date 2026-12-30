//! How this repository builds its views, each for speed, since a view draws again at every event and
//! its every instruction is a person's wait, and which programs a view knows by name.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::calls::may_be_asked_by_all;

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

/// The programs that views, and the crates they are built from, may know by name, each with what
/// only that program holds. Everything else a view reads or does goes by a trait (docs/roles.md,
/// "Traits"), so that the program behind it can be replaced: a pair is added here only where the
/// screen is no use without that very program. The program a view ships in needs none, asked by the view
/// or by a crate it is built from, nor do the kernel's.
const PAIRS: [(&str, &str, &str); 30] = [
    (
        "chat-view",
        "conversations",
        "the one screen of what is saved, found by words and tags, and told of",
    ),
    (
        "conversations-view",
        "files",
        "a sealed room's attachments lie in a sealed folder",
    ),
    (
        "email-view",
        "conversations",
        "a mailbox's sealed room, through which its readers' devices had the keys it had of its own",
    ),
    (
        "encryption-view",
        "conversations",
        "what a thing of any program is called, asked at its place",
    ),
    (
        "explorer-view",
        "activity",
        "the lists of what accounts sent, and its grid of days",
    ),
    (
        "forge-view",
        "forge-ci",
        "what a change's checks run and say",
    ),
    (
        "huddle-view",
        "chat",
        "its live shape names a call's place by a chat room's id",
    ),
    (
        "network-view",
        "egress",
        "its switches, which have no screen of their own",
    ),
    (
        "network-view",
        "release",
        "its switches, which have no screen of their own",
    ),
    (
        "network-view",
        "updates",
        "the button that opens what is new",
    ),
    ("node-view", "updates", "the button that opens what is new"),
    (
        "policy-view",
        "forge",
        "whose repository or change a policy's key names",
    ),
    (
        "sidebar-view",
        "hierarchy",
        "the tree of folders is drawn and arranged there alone",
    ),
    (
        "sidebar-view",
        "pages",
        "a page deleted with its folder is brought back from Deleted pages, a screen of pages' own",
    ),
    (
        "software-view",
        "release",
        "what another network's update brings, and how it stands",
    ),
    (
        "speech-view",
        "huddle",
        "a talk with an agent goes on in a call",
    ),
    (
        "task-view",
        "forge",
        "a task's steps hold a code change's commits, checks and reviews",
    ),
    (
        "triggers-view",
        "metrics",
        "the figures its conditions stand on",
    ),
    ("chat-sealed", "conversations", "sealed rooms"),
    ("conversations-sealed", "conversations", "sealed words"),
    ("email-sealed", "conversations", "a mailbox's sealed room"),
    ("files-sealed", "files", "sealed folders"),
    (
        "releaser",
        "release",
        "an update as another network packed it",
    ),
    (
        "starting-team",
        "chat",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "conversations",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "egress",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "files",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "hierarchy",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "metrics",
        "the programs a new network's first team is set up with",
    ),
    (
        "starting-team",
        "triggers",
        "the programs a new network's first team is set up with",
    ),
];

struct Crate {
    name: String,
    is_a_shipped_view: bool,
    // The program a view ships in.
    rides: Option<String>,
    links: Vec<PathBuf>,
}

fn crate_at(folder: &Path) -> Crate {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap();
    let manifest: Table = toml::from_str(&manifest).unwrap();
    let package = &manifest["package"];
    let ships = package
        .get("metadata")
        .and_then(|said| said.get("ducktape"));
    let rides = ships.and_then(|ships| ships.get("rides")?.as_str());
    let features = manifest.get("features");
    let examples = features.and_then(|features| features.get("examples")?.as_array());
    let is_an_examples = |name: &str| {
        let taken = Value::String(format!("dep:{name}"));
        examples.is_some_and(|examples| examples.contains(&taken))
    };
    let links = manifest.get("dependencies").and_then(Value::as_table);
    let links = links.into_iter().flatten();
    let links = links.filter(|(name, _)| !is_an_examples(name));
    let links = links.filter_map(|(_, link)| link.get("path")?.as_str());
    let links = links.map(|path| folder.join(path).canonicalize().unwrap());
    Crate {
        name: package["name"].as_str().unwrap().to_owned(),
        is_a_shipped_view: ships.is_some(),
        rides: rides.map(str::to_owned),
        links: links.collect(),
    }
}

// The program whose contract a crate is, by the name it is asked by.
fn contract_of(name: &str) -> Option<&str> {
    let program = name.strip_suffix("-contract")?;
    Some(program.strip_prefix("halo-extension-").unwrap_or(program))
}

// Each crate `view` is built from, itself among them, with each program it knows by name that is neither
// the one the view ships in nor the kernel's.
fn named_by(view: PathBuf) -> BTreeSet<(String, String)> {
    let rides = crate_at(&view).rides;
    let mut waiting = vec![view];
    let mut read = BTreeSet::new();
    let mut named = BTreeSet::new();
    while let Some(folder) = waiting.pop() {
        if !read.insert(folder.clone()) {
            continue;
        }
        let from = crate_at(&folder);
        for link in from.links {
            let linked = crate_at(&link).name;
            let Some(program) = contract_of(&linked) else {
                waiting.push(link);
                continue;
            };
            let is_own = rides.as_deref() == Some(program);
            if !(is_own | may_be_asked_by_all(program)) {
                named.insert((from.name.clone(), program.to_owned()));
            }
        }
    }
    named
}

#[test]
fn a_view_knows_another_program_by_name_only_where_its_screen_needs_that_very_one() {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    let folders = folders_in(&apps.canonicalize().unwrap()).into_iter();
    let views: Vec<PathBuf> = folders
        .filter(|folder| folder.to_string_lossy().ends_with("-view"))
        .filter(|folder| crate_at(folder).is_a_shipped_view)
        .collect();
    assert!(!views.is_empty(), "no view in {}", apps.display());
    let named: BTreeSet<(String, String)> = views.into_iter().flat_map(named_by).collect();
    let pairs = PAIRS.map(|(view, program, _)| (view.to_owned(), program.to_owned()));
    let pairs = BTreeSet::from(pairs);
    let unsaid: Vec<_> = named.difference(&pairs).collect();
    let over: Vec<_> = pairs.difference(&named).collect();
    assert!(
        unsaid.is_empty() && over.is_empty(),
        "by name with no pair: {unsaid:#?}\nno longer by name: {over:#?}"
    );
}
