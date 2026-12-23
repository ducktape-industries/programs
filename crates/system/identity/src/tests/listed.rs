// view::listed: a revoked account is the one account no list shows, and every view crate that
// reads a list of accounts filters it through listed, account_listed or Names::from_accounts.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::{Account, Card, Category, Control, Kind, Life, Standing, view};

const READS: [&str; 5] = [
    "identity_contract::ask::List {",
    "identity_contract::ask::Managed {",
    "ask::Accounts {",
    "harness_contract::ask::Cards {",
    "harness_contract::ask::Agents {",
];

const FILTERS: [&str; 4] = [
    "view::listed(",
    "view::standing_listed(",
    "view::account_listed",
    "Names::from_accounts(",
];

const LOOKUPS: [(&str, &str); 8] = [
    (
        "app/chat-view/src/queries.rs",
        "fetches the accounts notifier.rs and session.rs hand to Names::from_accounts",
    ),
    (
        "app/files-view/src/queries.rs",
        "names the owner a file names",
    ),
    (
        "app/node-view/src/queries.rs",
        "names the operator a validator names",
    ),
    (
        "app/harness-view/src/read.rs",
        "the agent view's groups fold revoked agents (ui/mod.rs); it also reads the model gateway's accounts, not the network's",
    ),
    (
        "app/harness-view/src/stats.rs",
        "says who spent in the hours shown, an agent revoked since among them",
    ),
    (
        "app/pages-view/src/store.rs",
        "names the account a page's mention names",
    ),
    (
        "app/conversations-view/src/queries.rs",
        "fetches the accounts it keeps and hands to Names::from_accounts in conversations_contract::view::named",
    ),
    (
        "app/forge-view/src/queries.rs",
        "names and draws whoever wrote, reviewed or owns something; its names go through Names::from_accounts",
    ),
];

fn program(standing: Standing) -> Kind {
    Kind::Program {
        manager: 1,
        category: Category::Agent,
        standing,
        script: None,
    }
}

#[test]
fn only_a_revoked_program_account_goes_unlisted() {
    assert!(view::listed(&Kind::User));
    assert!(view::listed(&Kind::System("forge".into())));
    assert!(view::listed(&program(Standing::Active)));
    assert!(view::listed(&program(Standing::Suspended)));
    assert!(!view::listed(&program(Standing::Revoked)));
    assert!(!view::standing_listed(Standing::Revoked));
    assert_eq!(
        design::named("scout", &program(Standing::Revoked)),
        "scout (revoked)"
    );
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
fn a_revoked_user_or_program_account_goes_unlisted() {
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
    assert!(!view::account_listed(&revoked_user));
    assert!(!view::account_listed(&revoked_agent));
    assert!(view::account_listed(&user));
    assert!(view::account_listed(&system));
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

#[test]
fn every_view_reading_a_list_of_accounts_filters_it() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for group in ["app", "sdk"] {
        let members = std::fs::read_dir(crates.join(group)).expect("the crates of a group");
        for member in members.flatten() {
            if member.file_name().to_string_lossy().ends_with("-view") {
                sources(&member.path().join("src"), &mut files);
            }
        }
    }
    let mut unfiltered = Vec::new();
    let mut reading = BTreeSet::new();
    for file in files {
        let source = std::fs::read_to_string(&file).expect("a source reads");
        let code: Vec<&str> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        let text = code.join("\n");
        let at = file
            .strip_prefix(&crates)
            .unwrap_or(&file)
            .to_string_lossy()
            .into_owned();
        let reads = READS.iter().any(|asked| text.contains(asked));
        let filters = FILTERS.iter().any(|filter| text.contains(filter));
        let exempt = LOOKUPS.iter().any(|(path, _)| *path == at);
        let skipped = reads && !filters && !exempt;
        if skipped {
            unfiltered.push(at.clone());
        }
        if reads {
            reading.insert(at);
        }
    }
    assert!(
        unfiltered.is_empty(),
        "these read a list of accounts and never call identity_contract::view::listed: {unfiltered:?}"
    );
    let stale: Vec<_> = LOOKUPS
        .iter()
        .filter(|(path, _)| !reading.contains(*path))
        .collect();
    assert!(
        stale.is_empty(),
        "these lookups read no list any more: {stale:?}"
    );
}
