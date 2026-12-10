//! forge: a git server as a ducktape program, `gitcore` (objects, packs,
//! walks, diffs, the wire) over `store`. The [`Forge`] program runs natively
//! over `program::MockHost` (tests, fixtures); its wasm exports are its program/ crate's.
//!
//! A write is an [`Op`] run as a [`Principal`] (the account the host
//! resolved, [`ExecCtx::sender_account`](program::ExecCtx::sender_account):
//! a key's, a program's own or the agent a program sends it for, never the
//! chain's), a read a [`Query`] answered by a [`Reply`]. The layout, in
//! reading order:
//!
//! - `contract.rs`, `read_contract.rs`, `review_contract.rs`: the wire
//! - `program.rs`: [`Forge`], the program: the account resolved, then one
//!   match over every op and one over every query
//! - `state.rs`: every table and index, declared once
//! - `ops.rs`: the repository ops; `changes.rs` the change ops
//! - `queries.rs`, `reads.rs`, `diffs.rs`, `change_queries.rs`: the answers
//!   to its repository, object and change questions
//! - `objects.rs`: git objects over the store's blobs
//! - `description.rs`: [`describe()`], an op in a person's words

// The wire, as a view and a git client see it.
mod adopt;
mod ci_contract;
mod contract;
mod conversation;
mod previews;
mod read_contract;
mod review_contract;

mod change_heads;
mod change_queries;
mod changes;
mod checks;
mod ci;
mod collect;
mod conflicts;
mod description;
mod diffs;
mod examples;
mod halo;
mod line;
mod links;
mod objects;
mod ops;
mod queries;
mod reach;
mod reads;
mod state;
pub mod tool;
mod watchers;

mod program;

pub use ci_contract::*;
pub use collect::STAGE_ROOTED_BLOCKS;
pub use conflicts::merge_conflict_message;
pub use contract::*;
pub use conversation::{CHANGE_KIND, NOTICE, change_conversation, change_named};
pub use description::describe;
pub use halo::ForgeHalo;
pub use links::{CodeLink, change_link, code_link, line_range};
pub use objects::{blob_id_of, hash_of};
pub use ops::PROGRAM;
pub use program::Forge;

/// Every table forge keeps, as a block's writes name them: what a follower
/// of `program.changes` plays back in a test to say which a block touched.
pub mod tables {
    pub use crate::state::{
        ACTIVITY, ARCHIVED, AUTHORED, AUTHORSHIP, BOUNDS, CHANGES, CLOSED_HEADS, CUSTODY,
        INITIAL_REF_TARGETS, INVOLVED, MERGE_ASKS, MERGE_BY_COMMIT, MERGE_LINE, MERGE_PLACE,
        MERGE_STAGED, MERGE_STAGING, NAMED, NEWEST_NAMED, NOTICES, NUMBERS, OBJECTS, PLACES,
        PROTECTED, Place, REFS, REPOS, REPOS_DEFAULTING_TO_OWNER, REVIEWS, SETTINGS_CUSTODY,
        STAGED, STATUSES, UNREACHED, WATCHERS, WRITES,
    };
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
