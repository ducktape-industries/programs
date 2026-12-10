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

pub const PROGRAM: &str = "forge";

pub const CHANGE_KIND: &str = "change";

/// forge as its callers speak to it.
pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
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
            "Unstored",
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
