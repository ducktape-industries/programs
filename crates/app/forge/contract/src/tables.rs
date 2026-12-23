//! Every table forge keeps, declared once with the rows it holds: what a view follows and reads.
use crate::{
    Bounds, Change, CommitStatus, MergeLeft, MergeWaiting, ObjectKind, Principal, Repo, Review,
    StagedMerge, Unreached,
};
use crate::{CiCheck, CiForgeInput, CiNeed, CiOutputs, CiRun, CiTarget};
use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_contract::Party;
use store::{Item, Kind, Map, Owned, Set, Shrunk};

/// The bounds forge was founded with.
pub const BOUNDS: Item<Bounds> = Item::new("bounds");
pub const FILE_LIMIT: Item<u64> = Item::new("file-limit");
pub const REVIEW_REQUIRED: Set<String> = Set::new("review-required/");
/// Each repository's required statuses: a context and the reporter whose status it must be.
pub const STATUS_REQUIRED: Map<(String, String), Principal> = Map::new("status-required/");
pub const WRITES: Item<u64> = Item::new("writes");
/// One record per repository, by name.
pub const REPOS: Map<String, Repo> = Map::new("p/");
/// Index: every repository by its last activity, newest first.
pub const ACTIVITY: Set<(u64, String)> = Set::new("a/");
/// Each repository's owner by the ownership role's record, and the counts a listing shows of it.
pub const REPO_INDEX: Map<String, RepoIndex> = Map::new("repo-index/");
/// Index: `ACTIVITY` by owner, each by the borsh of the party `REPO_INDEX` names.
pub const REPOS_BY_OWNER: Set<(Vec<u8>, u64, String)> = Set::new("repos-by-owner/");
/// How many repositories `ACTIVITY` holds.
pub const REPO_COUNT: Item<u64> = Item::new("repo-count");
/// How far the walk that gives every repository its `REPO_INDEX` row has come.
pub const REPOS_INDEXED: Item<IndexWalk> = Item::new("repos-indexed");
/// Each repository's refs and the oid bytes each points at.
pub const REFS: Map<(String, Vec<u8>), Vec<u8>> = Map::new("r/");
/// The last change number each repository gave out.
pub const NUMBERS: Map<String, u64> = Map::new("n/");
pub const CHANGES: Map<(String, u64), Shrunk<Change>> = Map::new("c/");
pub type ChangeHeads = (Option<String>, Option<String>);
pub const CLOSED_HEADS: Map<(String, u64), ChangeHeads> = Map::new("closed-heads/");

pub const INITIAL_REF_TARGETS: Map<(String, Vec<u8>), Option<Vec<u8>>> =
    Map::new("initial-ref-targets/");
/// Reviews by repository, change number and review id.
// Each review is its author's, of the kind `forge.review`: no op rewrites or deletes one.
pub const REVIEWS: Map<(String, u64, u64), Shrunk<Owned<Review>>> = Map::new("v/");
// Each change's authorship, of the kind `forge.change`: its author's from `ChangeOpen` on. The
// change's record (`CHANGES`) is shared, since reviews, closes and merges by others write it; the
// ops that reshape what the author set (`ChangeEdit`, `ChangeRepoint`, `Rebase`) write this row
// too, so the change's policy decides them. A change opened before this row existed has none
// until a migration writes it.
pub const AUTHORSHIP: Map<(String, u64), Owned<Authorship>> = Map::new("o/");
// Each repository's custody, of the kind `forge.repo`: its creator's from `Create` on. The
// repository's record (`REPOS`) is shared, since every op on it marks it active; each op the
// repository's policy decides (`ops::governed`: pushes, merges, branch rules, closing another's
// change) writes this row too. A repository created before this row existed has none until a
// migration writes it.
pub const CUSTODY: Map<String, Owned<Custody>> = Map::new("k/");
pub const SETTINGS_CUSTODY: Map<String, Owned<SettingsCustody>> = Map::new("f/");
/// Index: the reviews one principal submitted on one change, oldest first.
pub const AUTHORED: Set<(String, u64, Principal, u64)> = Set::new("u/");
/// Index: the changes a principal authored, is asked to review, or reviewed.
pub const INVOLVED: Set<(Principal, String, u64)> = Set::new("i/");
pub const OPEN_CHANGES_BY_SOURCE: Set<(String, Vec<u8>, u64)> = Set::new("j/");
pub const REPOS_WITH_OPEN_CHANGES_INDEXED: Set<String> = Set::new("t/");
pub const OPEN_CHANGES_BY_TARGET: Set<(String, Vec<u8>, u64)> = Set::new("open-targets/");
pub const REPOS_WITH_OPEN_TARGETS_INDEXED: Set<String> = Set::new("open-targets-indexed/");
pub const MERGED_SOURCES: Set<(String, Vec<u8>, String)> = Set::new("merged-sources/");
pub const REPOS_WITH_MERGED_SOURCES_INDEXED: Set<String> = Set::new("merged-sources-indexed/");
// Each repository's protected branches besides its head, which always is: no rebase moves
// one, no `DeleteBranch` deletes one, and where statuses are required no push moves one.
pub const PROTECTED: Set<(String, Vec<u8>)> = Set::new("b/");
// The programs that watch forge, each with the prefix it hears events under.
pub const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("w/");
// Each commit that headed a change, its squash in a merge line or its merge: by repository, commit
// and change, so a check on it is announced as related to the change.
pub const HEADED: Set<(String, String, u64)> = Set::new("headed/");
// How many notices forge posted in its changes' conversations, which names each one's id.
pub const NOTICES: Item<u64> = Item::new("notices");
// Every status a reporter gave a commit: by repository, commit, reporter and context.
pub const STATUSES: Map<(String, String, Principal, String), CommitStatus> = Map::new("s/");
// The archived repositories, by name. `ACTIVITY` holds none of them, so `Repos` lists none.
pub const ARCHIVED: Set<String> = Set::new("h/");
pub const REPOS_DEFAULTING_TO_OWNER: Set<String> = Set::new("d/");
pub const PLACES: Map<Vec<u8>, Place> = Map::new("e/");
// What a stage held before `STAGED_BY` named who staged it: the next collection drops these.
pub const STAGED: Map<Vec<u8>, u64> = Map::new("collect-staged/");
// Each object a stage stored, who staged it and into which repository, until a ref reaches it or
// they give the upload up; `STAGED_IN` is the same row read from its stager's side.
pub const STAGED_BY: Set<(Vec<u8>, Principal, String)> = Set::new("collect-staged-by/");
pub const STAGED_IN: Set<(Principal, String, Vec<u8>)> = Set::new("collect-staged-in/");
// Every object forge holds, by oid: what a flush stored and what an earlier collection walked.
pub const OBJECTS: Set<Vec<u8>> = Set::new("collect-objects/");
// The collection forge's node works out off chain: refs gone, the open one, what it let go of.
pub const UNREACHED: Item<Unreached> = Item::new("unreached");
// Each object named while a collection was open, by the height it was named at.
pub const NAMED: Set<(u64, Vec<u8>)> = Set::new("unreached-named/");
pub const NEWEST_NAMED: Item<u64> = Item::new("unreached-newest");
pub const MERGE_LINE: Map<(String, Vec<u8>, u64), MergeWaiting> = Map::new("merge-line/");
pub const MERGE_PLACE: Map<(String, u64), (Vec<u8>, u64)> = Map::new("merge-place/");
pub const MERGE_LEFT: Map<(String, u64), MergeLeft> = Map::new("merge-left/");
pub const MERGE_STAGED: Map<(String, Vec<u8>), StagedMerge> = Map::new("merge-staged/");
pub const MERGE_BY_COMMIT: Map<(String, String), Vec<u8>> = Map::new("merge-commit/");
pub const MERGE_ASKS: Item<u64> = Item::new("merge-asks");
pub const MERGE_STAGING: Map<u64, (String, Vec<u8>)> = Map::new("merge-staging/");
pub const CI_LAST_RUN: Item<u64> = Item::new("ci-last-run");
pub const CI_LAST_CHECK: Item<u64> = Item::new("ci-last-check");
pub const CI_RUNS: Map<u64, CiRun> = Map::new("ci-runs/");
pub const CI_TARGETS: Map<u64, CiTarget> = Map::new("ci-targets/");
pub const CI_FORGE_INPUTS: Map<(u64, String), Vec<CiForgeInput>> = Map::new("ci-forge-inputs/");
pub const CI_KEEPS_OUTPUTS_AS: Map<(u64, String), String> = Map::new("ci-keeps-outputs-as/");
pub const CI_KEEPS_OUTPUTS_IN_FILES: Set<(u64, String)> = Set::new("ci-keeps-outputs-in-files/");
pub const CI_CHECKS: Map<u64, CiCheck> = Map::new("ci-checks/");
pub const CI_BY_COMMIT: Set<(String, String, u64)> = Set::new("ci-by-commit/");
pub const CI_BY_RUN: Set<(u64, u64)> = Set::new("ci-by-run/");
pub const CI_BY_EVENT: Set<(String, Vec<u8>, u64)> = Set::new("ci-by-event/");
pub const CI_LINES: Set<(String, Vec<u8>, u64)> = Set::new("ci-lines/");
pub const CI_KEEP_STARTED: Set<u64> = Set::new("ci-keep-started/");
// The change whose merge made each commit, and the newest run a check passed in on each branch, by
// repository, ref and context.
pub const CI_LANDED: Map<(String, String), u64> = Map::new("ci-landed/");
pub const CI_PASSED: Map<(String, Vec<u8>, String), u64> = Map::new("ci-passed/");
pub const CI_QUEUED_FOR: Set<(u64, u64)> = Set::new("ci-queued-for/");
pub const CI_MET: Map<u64, Vec<CiNeed>> = Map::new("ci-met/");
pub const CI_OUTPUTS: Map<u64, CiOutputs> = Map::new("ci-outputs/");
pub const CI_HOLDING: Set<(Vec<u8>, u64)> = Set::new("ci-holding/");
pub const CI_ASKING: Map<u64, u64> = Map::new("ci-asking/");
pub const CI_COMPUTE_RUNS: Map<u64, u64> = Map::new("ci-compute-runs/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct RepoIndex {
    pub owner: Party,
    pub counts: RepoCounts,
}

/// A repository's branches, tags and open changes from a branch.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize,
)]
pub struct RepoCounts {
    pub branches: u64,
    pub tags: u64,
    pub open_changes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub enum IndexWalk {
    After(Vec<u8>),
    Done,
}

/// Where an object's entry lies in a pack blob Forge holds; an object with no place is the blob whose id is its oid.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Place {
    pub pack: BlobId,
    pub offset: u64,
    pub end: u64,
    pub kind: ObjectKind,
    pub len: u64,
    pub base: Option<BlobId>,
    pub depth: u64,
}

impl Kind for Review {
    const KIND: &'static str = "forge.review";
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Authorship {
    pub author: Principal,
    // how many times the author's side of the change was reshaped
    pub rev: u64,
}

impl Kind for Authorship {
    const KIND: &'static str = "forge.change";
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Custody {
    pub owner: Principal,
    // how many ops the repository's policy decided
    pub rev: u64,
}

impl Kind for Custody {
    const KIND: &'static str = "forge.repo";
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct SettingsCustody {
    pub owner: Principal,
    pub rev: u64,
}

impl Kind for SettingsCustody {
    const KIND: &'static str = "forge.settings";
}

pub const RETIRED_PREFIXES: [&str; 16] = [
    "ci-asked/",
    "collect-again",
    "collect-frontier/",
    "collect-kept/",
    "collect-swept",
    "collection",
    "ended-rooms",
    "g/",
    "l/",
    "m/",
    "q/",
    "queue-seq",
    "system-message-seq",
    "x/",
    "y/",
    "z/",
];
