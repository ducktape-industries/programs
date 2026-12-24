//! What a view asks of the accounts: never everyone's, which grow with the network, and of the
//! lists it does read it leaves a revoked account out, or says that it is one.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::{Account, Card, Category, Control, Kind, Life, Standing};

const EVERYONE: [&str; 3] = [
    "identity_contract::ask::List",
    "identity_contract::ask::Profiles",
    "identity_contract::ask::Narrowed",
];

const LISTS_THEM_A_PAGE_AS_SCROLLED: &str = "app/explorer-view/src/queries.rs";

const READS: [&str; 3] = [
    "identity_contract::ask::Managed {",
    "harness_contract::ask::Cards {",
    "harness_contract::ask::Agents {",
];

const FILTERS: [&str; 3] = [".revoked", "Standing::Revoked", "Standing::Active"];

const LOOKUPS: [(&str, &str); 2] = [
    (
        "app/harness-view/src/read.rs",
        "the agent view's groups fold revoked agents (ui/mod.rs)",
    ),
    (
        "app/harness-view/src/stats.rs",
        "says who spent in the hours shown, an agent revoked since among them",
    ),
];

#[test]
fn a_revoked_agent_is_said_to_be_one() {
    let revoked = Kind::Program {
        manager: 1,
        category: Category::Agent,
        standing: Standing::Revoked,
        script: None,
    };
    assert_eq!(design::named("scout", &revoked), "scout (revoked)");
    assert_eq!(design::named("ada", &Kind::User), "ada");
}

fn account(control: Control) -> Account {
    Account {
        number: 112,
        card: Card {
            name: "j733-we".into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

#[test]
fn an_account_that_can_never_act_again_is_revoked() {
    let key = crate::Key {
        scheme: ::program::Scheme::Ed25519,
        key: b"k".to_vec(),
        label: None,
        added_at: 0,
    };
    let revoked_user = account(Control::User { keys: Vec::new() });
    let user = account(Control::User { keys: vec![key] });
    let revoked_agent = account(Control::Program {
        manager: 1,
        category: Category::Agent,
        life: Life::Revoked,
        script: None,
    });
    let system = account(Control::System {
        program: "forge".into(),
    });
    assert!(revoked_user.revoked());
    assert!(revoked_agent.revoked());
    assert!(!user.revoked());
    assert!(!system.revoked());
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let test = name == "tests" || name == "tests.rs";
        if test {
            continue;
        }
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

fn views() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for group in ["app", "sdk"] {
        let members = std::fs::read_dir(crates.join(group)).expect("the crates of a group");
        for member in members.flatten() {
            let name = member.file_name();
            let is_view = (name == "view") | name.to_string_lossy().ends_with("-view");
            if is_view {
                sources(&member.path().join("src"), &mut files);
            }
        }
    }
    let read = |file: PathBuf| {
        let source = std::fs::read_to_string(&file).expect("a source reads");
        let code = source.lines();
        let code: Vec<&str> = code
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        let at = file.strip_prefix(&crates).unwrap_or(&file);
        (at.to_string_lossy().into_owned(), code.join("\n"))
    };
    files.into_iter().map(read).collect()
}

fn names(source: &str, any: &[&str]) -> bool {
    any.iter().any(|asked| source.contains(asked))
}

#[test]
fn no_view_reads_everyones_accounts() {
    let everyone = views()
        .into_iter()
        .filter(|(_, source)| names(source, &EVERYONE));
    let reading: Vec<String> = everyone.map(|(at, _)| at).collect();
    assert_eq!(
        reading,
        [LISTS_THEM_A_PAGE_AS_SCROLLED],
        "ask for the accounts drawn (view::accounts), find one by its name (Named), or list and \
         count one kind of them a page at a time (Among, Count)"
    );
}

#[test]
fn every_view_reading_a_list_of_agents_knows_the_revoked_ones() {
    let views = views();
    let reads = |(_, source): &&(String, String)| names(source, &READS);
    let reading: Vec<&(String, String)> = views.iter().filter(reads).collect();
    let is_lookup = |at: &str| LOOKUPS.iter().any(|(path, _)| *path == at);
    let unfiltered: Vec<&str> = (reading.iter())
        .filter(|(at, source)| !names(source, &FILTERS) & !is_lookup(at))
        .map(|(at, _)| at.as_str())
        .collect();
    assert!(
        unfiltered.is_empty(),
        "these read a list of agents and never ask which are revoked: {unfiltered:?}"
    );
    let read: BTreeSet<&str> = reading.iter().map(|(at, _)| at.as_str()).collect();
    let stale: Vec<_> = (LOOKUPS.iter())
        .filter(|(path, _)| !read.contains(path))
        .collect();
    assert!(stale.is_empty(), "these read no list any more: {stale:?}");
}
