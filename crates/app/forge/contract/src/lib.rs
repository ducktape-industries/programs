//! forge's wire: the ops, queries and replies a view and a git client speak, the tables a view
//! follows, the forge_* tools' arguments, and how a git object is named among the network's blobs.
mod contract;
mod conversation;
mod examples;
mod links;
mod objects;
mod read_contract;
mod review_contract;
pub mod tables;
mod told;
pub mod tool;

pub use contract::*;
pub use conversation::{NOTICE, change_conversation, change_id, change_named};
pub use links::{
    CheckLink, change_link, change_message_link, change_path, change_title, check_link,
    commit_link, commit_path, line_range, names_a_commit,
};
pub use objects::{blob_id_of, hash_kind_of, hash_of, oid_of};
pub use told::REVIEW;

pub const PROGRAM: &str = "ducktape-industries/forge";

pub const ROLE: &str = abi::role::FORGE;

pub const CHANGE_KIND: &str = "change";

pub fn repo_link(authority: &str, repo: &str) -> Option<String> {
    ducklink::path(PROGRAM, &[]).map(|forge| format!("duck://{authority}/{forge}/{repo}"))
}

/// forge as its callers speak to it.
pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[test]
fn a_repo_link_names_forge_by_its_contract_id() {
    assert_eq!(
        repo_link("dognet-b5b6ea90", "app").as_deref(),
        Some("duck://dognet-b5b6ea90/@ducktape-industries/forge/app")
    );
    assert_eq!(
        repo_link("<label>-<salt>", "<repo>").as_deref(),
        Some("duck://<label>-<salt>/@ducktape-industries/forge/<repo>")
    );
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Create",
            "Configure",
            "-",
            "-",
            "Push",
            "Merge",
            "ChangeOpen",
            "ChangeEdit",
            "ChangeClose",
            "ReviewSubmit",
            "Stage",
            "SquashMerge",
            "Rebase",
            "ChangeRepoint",
            "DeleteBranch",
            "Protect",
            "-",
            "-",
            "-",
            "Status",
            "-",
            "-",
            "-",
            "AdoptOwners",
            "Archive",
            "Dispatch",
            "-",
            "-",
            "-",
            "RequireReview",
            "-",
            "RequireStatus",
            "-",
            "Tool",
            "-",
            "MergeAsk",
            "MergeLeave",
            "MergeStage",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Retarget",
            "Prune",
            "-",
            "-",
            "-",
            "Transferred",
            "SetFileLimit",
            "Unstage",
            "LetChecksGo",
            "CarryOn",
            "Receive",
            "SetMergeDepth",
            "MergeStageRefused",
            "ChangeAmend",
            "SettingsEdit",
            "DropWatch",
            "ChangeRetarget",
            "TellApproval",
        ]
    );
}

#[test]
fn watched_variants_only_append() {
    assert_eq!(
        describe::variants::<Watched>(),
        [
            "Moved",
            "Opened",
            "-",
            "Closed",
            "Merged",
            "Reviewed",
            "-",
            "Dispatched",
            "Status",
            "Edited",
            "Head",
            "Staged",
            "Left",
        ]
    );
}

#[test]
fn a_table_prefix_is_declared_once_and_no_retired_one_comes_back() {
    let source = include_str!("tables.rs");
    let declared = source.match_indices("::new(\"").map(|(at, opening)| {
        let scanned = !source[..at].ends_with("Item");
        let rest = &source[at + opening.len()..];
        (scanned, rest.split('"').next().unwrap_or_default())
    });
    let retired = tables::RETIRED_PREFIXES
        .iter()
        .map(|prefix| (true, *prefix));
    let every: Vec<(bool, &str)> = declared.chain(retired).collect();
    for (at, (scanned, prefix)) in every.iter().enumerate() {
        for (other_at, (_, other)) in every.iter().enumerate() {
            let clash = other == prefix || (*scanned && other.starts_with(prefix));
            assert!(at == other_at || !clash, "{other} lies under {prefix}");
        }
    }
}

#[test]
fn a_repository_names_a_space_by_an_account_number() {
    for good in ["app", "~21/app", "~0/x.y"] {
        assert!(valid_repo_name(good), "{good}");
    }
    for bad in [
        "~21",
        "~021/app",
        "~+21/app",
        "~21/app/more",
        "~x/app",
        "21/app",
        "~21/.app",
        "~21/",
        "/app",
        "a~b",
    ] {
        assert!(!valid_repo_name(bad), "{bad}");
    }
    assert_eq!(space_of("~21/app"), Some(21));
    assert_eq!(space_of("app"), None);
}

#[test]
fn a_name_that_is_none_says_what_is_wrong_with_it_first() {
    for (name, fault) in [
        ("", NameFault::Empty),
        ("~21/", NameFault::Empty),
        ("team/app", NameFault::Space),
        ("my garden", NameFault::Character(' ')),
        ("my garden.git", NameFault::Character(' ')),
        ("정원", NameFault::Character('정')),
        ("~21", NameFault::Character('~')),
        (".github", NameFault::LeadingDot),
        ("garden.git", NameFault::EndsInGit),
    ] {
        assert_eq!(repo_name_fault(name), Some(fault), "{name}");
    }
    assert_eq!(repo_name_fault("garden.github"), None);
}

#[test]
fn every_key_forge_names_reads_back_as_what_it_names() {
    for repo in ["app", "~21/app", "~21/settings", "~21/changes"] {
        assert_eq!(key_of(&repo_key(repo)), Some(AccessKey::Repo(repo.into())));
        assert_eq!(
            key_of(&settings_key(repo)),
            Some(AccessKey::Settings(repo.into()))
        );
        assert_eq!(
            key_of(&change_key(repo, 7)),
            Some(AccessKey::Change {
                repo: repo.into(),
                n: 7,
            })
        );
    }
    assert_eq!(key_of(&space_key(21)), Some(AccessKey::Space(21)));
    for stray in ["", "~021", "x/y", "app/changes/x"] {
        assert_eq!(key_of(stray), None, "{stray}");
    }
}

#[test]
fn a_link_tail_opens_with_its_repository() {
    let tail = |link: &str| link.split('/').map(str::to_owned).collect::<Vec<_>>();
    let spaced = tail("~21/app/blob/x");
    assert_eq!(repo_in(&spaced), Some(("~21/app".to_owned(), &spaced[2..])));
    let plain = tail("app/7");
    assert_eq!(repo_in(&plain), Some(("app".to_owned(), &plain[1..])));
    assert_eq!(repo_in(&tail("~21")), None);
    assert_eq!(repo_segments("~21/app"), ["~21", "app"]);
}
