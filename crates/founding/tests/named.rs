//! Which programs each crate that ships links by name, read from the manifests: a program, the part of
//! it that a computer runs, a view, and whatever any of them is built from.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use checkout::crates_under;
use toml::{Table, Value};

type Pairs = (
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
);

/// Which crates may know which programs by name, and why no role and no trait holds what they share, or
/// what ends it (docs/roles.md, "Who may know a program by name").
const PAIRS: &[Pairs] = &[
    (
        &[
            "chat",
            "chat-contract",
            "chat-sealed",
            "conversations-sealed",
            "messaging-protocol",
        ],
        &["conversations"],
        "sealed rooms, until they are kept by encryption",
    ),
    (
        &["email-sealed", "email-view"],
        &["conversations"],
        "a mailbox's sealed room, through which its readers' devices had the keys it had of its own",
    ),
    (
        &[
            "chat-sealed",
            "conversations-sealed",
            "devices-sealed",
            "files-sealed",
            "files-halo",
            "mls-groups",
            "mls-keys",
            "mls-view",
            "secrets",
            "secrets-sealed",
        ],
        &["identity"],
        "the key an account's devices share, until it is kept by encryption",
    ),
    (
        &["conversations-view", "files-sealed"],
        &["files"],
        "sealed folders",
    ),
    (
        &["forge", "forge-view"],
        &["forge-ci"],
        "what a change's checks run and say",
    ),
    (
        &["forge-ci", "forge-ci-contract"],
        &["forge"],
        "what a change's checks run and say",
    ),
    (
        &["forge-sync", "forge-sync-halo"],
        &["forge"],
        "a mirror is a forge repository, moved ref by ref",
    ),
    (
        &["chat", "forge-sync", "push", "release"],
        &["crosspond"],
        "what it announces as it lets a network use their role or no longer does, and whose say that is",
    ),
    (
        &[
            "release",
            "release-view",
            "forge-sync",
            "forge-sync-view",
            "switch-card",
        ],
        &["crosspond"],
        "the switch for another network's updates or code, whose press has crosspond link the two first, offered only where that is the program that runs",
    ),
    (
        &["crosspond", "forge-sync"],
        &["approvals"],
        "taking back a vote they asked for, which the trait has no word for",
    ),
    (
        &["crosspond-view"],
        &["chat", "forge", "forge-sync"],
        "what each of them gives a network, on that network's page and only where it is the program that runs",
    ),
    (
        &["releaser", "software-view"],
        &["release"],
        "what another network's update brings, and how it stands",
    ),
    (
        &["triggers", "triggers-view"],
        &["metrics"],
        "the figures its conditions stand on",
    ),
    (
        &["secrets"],
        &["halo"],
        "what an older version left there is cleared once",
    ),
    (
        &["conversations-view", "model", "model-view"],
        &["harness"],
        "the link to the provider's sign-in form in harness's AI accounts tab, which the agents seat does not promise",
    ),
    (
        &["sidebar-view"],
        &["subscriptions"],
        "the link to the first request in Now, where the subscriptions role promises only the screen itself",
    ),
    (
        &["harness-view"],
        &["programs"],
        "Account, carried by programs, has the only file picker for an agent's photo",
    ),
    (
        &["programs"],
        &["identity"],
        "a name the founder's key still holds is settled once, as the code comes in",
    ),
    (
        &["connect"],
        &["identity"],
        "the reader keys its earlier builds gave are taken over once, as the code comes in",
    ),
    (
        &["founding-procedure"],
        &[
            "approvals",
            "attribution",
            "awaits",
            "chat",
            "conversations",
            "crosspond",
            "egress",
            "files",
            "forge-sync",
            "halo",
            "harness",
            "hierarchy",
            "identity",
            "metrics",
            "model",
            "ownership",
            "pages",
            "profile",
            "programs",
            "push",
            "release",
            "task",
            "valset",
            "workspace",
        ],
        "it sets up the very programs a founding file lists, which may be older than it",
    ),
    (
        &["starting-team"],
        &[
            "chat",
            "conversations",
            "files",
            "harness",
            "hierarchy",
            "identity",
            "metrics",
            "ownership",
            "programs",
            "triggers",
            "valset",
        ],
        "it sets up a new network's first team in the very programs a founding file lists",
    ),
];

struct Crate {
    name: String,
    links: Vec<PathBuf>,
}

// The features that bring what a crate's own examples and tests run it with.
const NOT_SHIPPED: [&str; 2] = ["examples", "testing"];

fn crate_at(folder: &Path) -> Crate {
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap();
    let manifest: Table = toml::from_str(&manifest).unwrap();
    let package = &manifest["package"];
    let features = manifest.get("features").and_then(Value::as_table);
    let of_tests = NOT_SHIPPED.map(|feature| features?.get(feature)?.as_array());
    let is_for_tests = |name: &str| {
        let taken = Value::String(format!("dep:{name}"));
        of_tests
            .iter()
            .flatten()
            .any(|takes| takes.contains(&taken))
    };
    let links = manifest.get("dependencies").and_then(Value::as_table);
    let links = links.into_iter().flatten();
    let links = links.filter(|(name, _)| !is_for_tests(name));
    let links = links.filter_map(|(_, link)| link.get("path")?.as_str());
    let links = links.map(|path| folder.join(path).canonicalize().unwrap());
    Crate {
        name: package["name"].as_str().unwrap().to_owned(),
        links: links.collect(),
    }
}

// Each crate that ships, with the program it is a part of: every program's own, what of it runs on a
// computer, each view, and what founds a network.
fn shipped(crates: &Path) -> Vec<(PathBuf, String)> {
    let programs = founding::HOMES.iter().flat_map(|(program, home)| {
        let parts = [""].iter().chain(founding::ITS_CODE);
        let parts = parts.map(move |part| crates.join(home).join(part));
        let parts = parts.filter(|part| part.join("Cargo.toml").is_file());
        parts.map(|part| (part, (*program).to_owned()))
    });
    let views = ["app", "system"].map(|group| crates_under(&crates.join(group)));
    let views = views.into_iter().flatten().filter(|view| view.ships);
    let views = views.map(|view| (view.folder, view.rides.unwrap_or_default()));
    let founds = crates.join("founding/procedure");
    let founds = (founds, "founding-procedure".to_owned());
    programs.chain(views).chain([founds]).collect()
}

// The program whose contract the crate in `folder` is.
fn contract_of(folder: &Path) -> Option<String> {
    let program = folder.ends_with("contract").then(|| folder.parent())??;
    Some(crate_at(program).name)
}

// Each crate that `part` of the program `own` is built from, itself among them, with each other program
// whose contract it links.
fn named_by((part, own): (PathBuf, String)) -> BTreeSet<(String, String)> {
    let mut waiting = vec![part];
    let mut read = BTreeSet::new();
    let mut named = BTreeSet::new();
    while let Some(folder) = waiting.pop() {
        if !read.insert(folder.clone()) {
            continue;
        }
        let from = crate_at(&folder);
        for link in from.links {
            match contract_of(&link) {
                Some(program) if program != own => {
                    named.insert((from.name.clone(), program));
                }
                _ => waiting.push(link),
            }
        }
    }
    named
}

#[test]
fn a_program_is_known_by_name_only_where_no_other_would_do() {
    let shipped = shipped(&checkout::root().join("crates")).into_iter();
    let named: BTreeSet<(String, String)> = shipped.flat_map(named_by).collect();
    let mut pairs = BTreeSet::new();
    for (crates, programs, _) in PAIRS {
        for from in *crates {
            let programs = programs.iter().map(|program| (*program).to_owned());
            pairs.extend(programs.map(|program| ((*from).to_owned(), program)));
        }
    }
    let unsaid: Vec<_> = named.difference(&pairs).collect();
    let over: Vec<_> = pairs.difference(&named).collect();
    assert!(
        unsaid.is_empty() && over.is_empty(),
        "by name with no pair: {unsaid:#?}\nno longer by name: {over:#?}"
    );
}

#[test]
fn what_is_asked_of_whichever_program_fills_a_role_stands_in_the_roles_own_crate() {
    let contracts = checkout::crates().into_iter().map(|it| it.folder);
    let contracts: Vec<PathBuf> = contracts
        .filter(|folder| contract_of(folder).is_some())
        .collect();
    assert!(!contracts.is_empty());
    let by_role = contracts.iter().filter(|folder| {
        let said = fs::read_to_string(folder.join("src/lib.rs")).unwrap();
        said.contains("const BY_ROLE: bool = true")
    });
    let by_role: Vec<String> = by_role.filter_map(|folder| contract_of(folder)).collect();
    assert_eq!(by_role, [""; 0], "each belongs in crates/roles");
}
