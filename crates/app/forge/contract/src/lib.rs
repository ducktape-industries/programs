//! forge's wire: the ops, queries and replies a view and a git client speak, the tables a view
//! follows, the forge_* tools' arguments, and how a git object is named among the network's blobs.
mod ci_contract;
mod contract;
mod examples;
mod objects;
mod read_contract;
mod review_contract;
pub mod tables;
pub mod tool;

pub use ci_contract::*;
pub use contract::*;
pub use objects::{blob_id_of, hash_kind_of, hash_of, oid_of};

pub const PROGRAM: &str = "ducktape-industries/forge";

pub const CHANGE_KIND: &str = "change";

pub fn repo_link(authority: &str, repo: &str) -> Option<String> {
    ducklink::path(PROGRAM, &[]).map(|forge| format!("duck://{authority}/{forge}/{repo}"))
}

/// forge as its callers speak to it.
pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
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
            "Watch",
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
            "Migrate",
            "SetTrain",
            "RequireReview",
            "-",
            "RequireStatus",
            "-",
            "Tool",
            "-",
            "MergeAsk",
            "MergeLeave",
            "MergeStage",
            "Trigger",
            "Rerun",
            "Claim",
            "Report",
            "Outputs",
            "Ask",
            "Heard",
            "AdoptRequired",
            "Discuss",
            "Unwatch",
            "Retarget",
            "Prune",
            "Unreached",
            "TellReviews",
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
