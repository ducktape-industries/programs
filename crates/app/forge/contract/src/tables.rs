//! Every table forge keeps, declared once with the rows it holds: what a view follows and reads.
use crate::{
    Bounds, Change, CommitStatus, MergeClock, MergeLeft, MergeTested, MergeWaiting, MergesTook,
    ObjectKind, Principal, Repo, Review, StagedMerge, Unreached, Watched,
};
use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_role::Party;
use store::{Indexed, Item, Kind, Map, Owned, Set, Shrunk};

/// The bounds forge was founded with.
pub const BOUNDS: Item<Bounds> = Item::new("bounds");
pub const FILE_LIMIT: Item<u64> = Item::new("file-limit");
pub const REVIEW_REQUIRED: Set<String> = Set::new("review-required/");
/// Each repository's required statuses: a context and the reporter whose status it must be.
pub const STATUS_REQUIRED: Map<(String, String), Principal> = Map::new("status-required/");
/// The link each repository that is a copy of one elsewhere names it by (`Op::LivesAt`).
pub const LIVES_AT: Map<String, String> = Map::new("lives-at/");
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
/// A repository by its name, or a change by when it was opened, the newest first after every repository:
/// nothing or `u64::MAX` less the height, the repository and the change's number or none.
pub type Called = (u64, String, u64);
/// Index: every word of each repository's name, and of each change's number and title.
pub const CALLED: Set<(String, Called)> = Set::new("called/");
pub const CALLED_WHOLE: Indexed = Indexed::new("called-whole");
pub const OPEN_CHANGES_BY_SOURCE: Set<(String, Vec<u8>, u64)> = Set::new("j/");
pub const REPOS_WITH_OPEN_CHANGES_INDEXED: Set<String> = Set::new("t/");
pub const OPEN_CHANGES_BY_TARGET: Set<(String, Vec<u8>, u64)> = Set::new("open-targets/");
pub const REPOS_WITH_OPEN_TARGETS_INDEXED: Set<String> = Set::new("open-targets-indexed/");
pub const MERGED_SOURCES: Set<(String, Vec<u8>, String)> = Set::new("merged-sources/");
pub const REPOS_WITH_MERGED_SOURCES_INDEXED: Set<String> = Set::new("merged-sources-indexed/");
// Each repository's protected branches besides its head, which always is: no rebase moves
// one, no `DeleteBranch` deletes one, and where a review or a status is required no push moves one.
pub const PROTECTED: Set<(String, Vec<u8>)> = Set::new("b/");
// Each program whose watch is kept from before subscriptions, and the prefix it hears events under.
pub const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("w/");
// Each commit that headed a change, its squash in a merge line or its merge: by repository, commit
// and change, so a check on it is announced as related to the change, and another change that lands
// with it while this one is open is not said to have landed it.
pub const HEADED: Set<(String, String, u64)> = Set::new("headed/");
// The open changes forge last announced as approved.
pub const APPROVED: Set<(String, u64)> = Set::new("approved/");
// How many notices forge posted in its changes' conversations, which names each one's id.
pub const NOTICES: Item<u64> = Item::new("notices");
// Every status a reporter gave a commit: by repository, commit, reporter and context.
pub const STATUSES: Map<(String, String, Principal, String), CommitStatus> = Map::new("s/");
// The archived repositories, by name. `ACTIVITY` holds none of them, so `Repos` lists none.
pub const ARCHIVED: Set<String> = Set::new("h/");
pub const REPOS_DEFAULTING_TO_OWNER: Set<String> = Set::new("d/");
pub const PLACES: Map<Vec<u8>, Place> = Map::new("e/");
// Each object an upload that goes on keeps, by who uploads it and into which repository.
pub const STAGED_IN: Set<(Principal, String, Vec<u8>)> = Set::new("collect-staged-in/");
// Every loose object that stays for good, by oid: what landed, what an earlier build stored and what turned up
// by its blob alone. What forge stored since and has not landed is in `NAMED`.
pub const OBJECTS: Set<Vec<u8>> = Set::new("collect-objects/");
// What each commit and tag forge holds names, by oid: a walk of history and a peeled tag read this
// row and not the object. The object is what it says; one an earlier build stored may have no row
// yet and is read itself.
pub const LINKS: Map<Vec<u8>, HeldLink> = Map::new("links/");
pub const MADE_FROM: Map<Vec<u8>, MadeFrom> = Map::new("made-from/");
pub const SPINES: Map<Vec<u8>, OnSpine> = Map::new("spines/");
pub const BROUGHT_BY: Set<(Vec<u8>, Vec<u8>)> = Set::new("spine-brought/");
pub const TAKEN_IN_BY: Set<(Vec<u8>, Vec<u8>)> = Set::new("spine-sides/");
pub const LANDED_IN: Set<(Vec<u8>, Vec<u8>)> = Set::new("spine-landed/");
pub const PLACED_BY_TREE: Set<(Vec<u8>, u64, Vec<u8>)> = Set::new("spine-trees/");
pub const TO_PLACE: Set<(u64, Vec<u8>)> = Set::new("spine-queue/");
pub const PLACING: Map<u64, Vec<u8>> = Map::new("spine-path/");
pub const PLACED_TO: Item<PlacedTo> = Item::new("spine-placed-to");
// Every object forge holds that has not landed, and every one it lacks and something it holds names.
pub const NAMED: Map<Vec<u8>, Named> = Map::new("named/");
// What forge's own runs have yet to do, each queue in its order: nothing is settled while a name waits to be
// counted, so what goes is named by nothing.
pub const TO_COUNT: Map<u64, ToCount> = Map::new("to-count/");
pub const TO_SETTLE: Map<u64, ToSettle> = Map::new("to-settle/");
pub const WAITING: Item<Waiting> = Item::new("to-count-and-settle");
// The height from which on forge counts. Until this row is there, all it stores is taken to stay.
pub const COUNTED: Item<u64> = Item::new("counted-from");
// Each commit an open change names in `NAMED`: what it stands at, and what its reviews were written at.
pub const NAMED_BY_CHANGES: Set<(String, u64, Vec<u8>)> = Set::new("named-by-changes/");
// How many objects nothing named any more forge let go of, and their bytes.
pub const UNREACHED: Item<Unreached> = Item::new("unreached");
pub const MERGE_LINE: Map<(String, Vec<u8>, u64), MergeWaiting> = Map::new("merge-line/");
pub const MERGE_PLACE: Map<(String, u64), (Vec<u8>, u64)> = Map::new("merge-place/");
pub const MERGE_LEFT: Map<(String, u64), MergeLeft> = Map::new("merge-left/");
/// Each change's turn in a target's line: the number of the ask it first came in by.
pub const MERGE_TURN: Map<(String, u64), (Vec<u8>, u64)> = Map::new("merge-turn/");
/// The changes waiting in a target's line whose source moved, until the line follows them.
pub const MERGE_MOVED: Set<(String, Vec<u8>, u64)> = Set::new("merge-moved/");
// The height the merge of a change was asked at, by the ask that landed it or waits in its line.
pub const MERGE_ASKED_AT: Map<(String, u64), u64> = Map::new("merge-asked-at/");
pub const MERGE_CLOCKS: Map<(String, u64), MergeClock> = Map::new("merge-clocks/");
pub const MERGES_TOOK: Map<String, MergesTook> = Map::new("merges-took/");
// The height a change was closed at.
pub const CLOSED_AT: Map<(String, u64), u64> = Map::new("closed-at/");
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

/// What forge made a commit from: the source of a squash or of a rebase. `rebased` goes as the commit lands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct MadeFrom {
    pub rebased: Option<Vec<u8>>,
    pub commits: Vec<Vec<u8>>,
}

/// How many held objects and roots name an object, and, where forge holds it, which objects it counts in.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Named {
    pub times: u64,
    pub names: Option<Vec<BlobId>>,
}

impl Named {
    pub fn is_held(&self) -> bool {
        self.names.is_some()
    }
}

/// Who stages an upload, and into which repository.
pub type Stager = (Principal, String);

/// Names to be counted, each with how often. A stage `by` keeps of one ends as it is counted.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct ToCount {
    pub by: Option<Stager>,
    pub names: Vec<(BlobId, u64)>,
}

/// Objects that are named once less, or, with `lands`, that stay for good since what names them does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct ToSettle {
    pub lands: bool,
    pub names: Vec<BlobId>,
}

/// The first row that waits in a queue, and where the next one is put.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize,
)]
pub struct Queue {
    pub first: u64,
    pub end: u64,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize,
)]
pub struct Waiting {
    pub to_count: Queue,
    pub to_settle: Queue,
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

pub const RETIRED_PREFIXES: [&str; 24] = [
    "ci-",
    "collect-again",
    "collect-frontier/",
    "collect-gone/",
    "collect-kept/",
    "collect-sorted",
    "collect-staged-by/",
    "collect-staged/",
    "collect-staying/",
    "collect-swept",
    "collect-unsettled/",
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
