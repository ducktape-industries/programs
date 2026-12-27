//! Every table forge keeps, declared once with the rows it holds: what a view follows and reads.
use crate::{
    Bounds, Change, CommitStatus, MergeLeft, MergeTested, MergeWaiting, ObjectKind, Principal,
    Repo, Review, StagedMerge, Unreached, Watched,
};
use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_contract::Party;
use store::{Indexed, Item, Kind, Map, Owned, Set, Shrunk};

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
// ops that reshape what the author set (`ChangeEdit`, `ChangeAmend`, `ChangeRepoint`, `Rebase`)
// write this row too, so the change's policy decides them. A change opened before this row existed has none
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
pub const CHANGES_BY_STATE: Set<(String, u8, u64)> = Set::new("changes-by-state/");
pub const CHANGES_BY_AUTHOR: Set<(String, Principal, u64)> = Set::new("changes-by-author/");
pub const REVIEWS_ASKED: Set<(Principal, String, u64)> = Set::new("reviews-asked/");
pub const CHANGES_LISTED: Indexed = Indexed::new("changes-listed");
pub const OPEN_CHANGES_BY_SOURCE: Set<(String, Vec<u8>, u64)> = Set::new("j/");
pub const REPOS_WITH_OPEN_CHANGES_INDEXED: Set<String> = Set::new("t/");
pub const OPEN_CHANGES_BY_TARGET: Set<(String, Vec<u8>, u64)> = Set::new("open-targets/");
pub const REPOS_WITH_OPEN_TARGETS_INDEXED: Set<String> = Set::new("open-targets-indexed/");
pub const MERGED_SOURCES: Set<(String, Vec<u8>, String)> = Set::new("merged-sources/");
pub const REPOS_WITH_MERGED_SOURCES_INDEXED: Set<String> = Set::new("merged-sources-indexed/");
// Each repository's protected branches besides its head, which always is: no rebase moves
// one, no `DeleteBranch` deletes one, and where statuses are required no push moves one.
pub const PROTECTED: Set<(String, Vec<u8>)> = Set::new("b/");
// Each program whose watch is kept from before subscriptions, and the prefix it hears events under.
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
// What each commit and tag forge holds names, by oid: a walk of history and a peeled tag read this
// row and not the object. The object is what it says; one an earlier build stored may have no row
// yet and is read itself.
pub const LINKS: Map<Vec<u8>, HeldLink> = Map::new("links/");
pub const MADE_FROM: Map<Vec<u8>, MadeFrom> = Map::new("made-from/");
pub const SPINES: Map<Vec<u8>, OnSpine> = Map::new("spines/");
pub const BROUGHT_BY: Set<(Vec<u8>, Vec<u8>)> = Set::new("spine-brought/");
pub const PLACED_BY_TREE: Set<(Vec<u8>, u64, Vec<u8>)> = Set::new("spine-trees/");
pub const TO_PLACE: Set<(u64, Vec<u8>)> = Set::new("spine-queue/");
pub const PLACING: Map<u64, Vec<u8>> = Map::new("spine-path/");
pub const PLACED_TO: Item<PlacedTo> = Item::new("spine-placed-to");
// The collection forge's node works out off chain: refs gone, the open one, what it let go of.
pub const UNREACHED: Item<Unreached> = Item::new("unreached");
pub const ROOTS_GONE: Map<String, u64> = Map::new("collect-gone/");
pub const UNSETTLED: Map<Vec<u8>, u64> = Map::new("collect-unsettled/");
pub const STAYING: Set<Vec<u8>> = Set::new("collect-staying/");
pub const SORTED: Item<Sorted> = Item::new("collect-sorted");
pub const MERGE_LINE: Map<(String, Vec<u8>, u64), MergeWaiting> = Map::new("merge-line/");
pub const MERGE_PLACE: Map<(String, u64), (Vec<u8>, u64)> = Map::new("merge-place/");
pub const MERGE_LEFT: Map<(String, u64), MergeLeft> = Map::new("merge-left/");
pub const MERGE_DEPTH: Map<String, u64> = Map::new("merge-depth/");
pub const MERGE_TESTED: Map<(String, Vec<u8>, u64), MergeTested> = Map::new("merge-tested/");
pub const MERGE_STAGED: Map<(String, Vec<u8>), StagedMerge> = Map::new("merge-staged/");
pub const MERGE_BY_COMMIT: Map<(String, String), Vec<u8>> = Map::new("merge-commit/");
pub const MERGE_ASKS: Item<u64> = Item::new("merge-asks");
pub const UNTOLD_CI: Item<Vec<Watched>> = Item::new("untold-ci");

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

/// What a commit names and when it was committed, or the object a tag names.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub enum HeldLink {
    Commit {
        tree: BlobId,
        parents: Vec<BlobId>,
        time: i64,
    },
    Tag(BlobId),
}

/// What forge made a commit from: the source of a squash or of a rebase.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct MadeFrom {
    pub rebased: Option<Vec<u8>>,
    pub commits: Vec<Vec<u8>>,
}

/// Whether `UNSETTLED` leaves out only what stays: from `doubted` on not, until a collection opened
/// since has walked all forge holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Sorted {
    pub doubted: u64,
    pub walked: Option<u64>,
}

impl Sorted {
    pub fn is_whole(&self) -> bool {
        self.walked.is_some_and(|walked| walked >= self.doubted)
    }
}

/// A commit's place on the way down through the parents that hold most.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct OnSpine {
    pub depth: u64,
    pub below: Option<BlobId>,
    pub jump: BlobId,
    pub holds: u64,
    pub reaches_a_root: bool,
    pub tree: BlobId,
    pub brought: Vec<BlobId>,
}

/// Where the next run goes on: nothing waits in `TO_PLACE` below that height, and `PLACING` holds that many.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize,
)]
pub struct PlacedTo {
    pub queued: u64,
    pub path: u64,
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

pub const RETIRED_PREFIXES: [&str; 18] = [
    "ci-",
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
    "unreached-named/",
    "unreached-newest",
    "x/",
    "y/",
    "z/",
];
