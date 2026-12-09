//! Every table forge keeps, declared once: the records, the indexes over
//! them and the counters. Git objects are not here: an object's blob id is
//! its oid (`objects`). People are [`Principal`]s: accounts.

use std::collections::BTreeMap;

use ::program::{BlobId, Error, ProgramId, code};
use ::program::{ExecCtx, QueryCtx, invalid, not_found};
use borsh::{BorshDeserialize, BorshSerialize};
use gitcore::{Hash, Oid};
use store::{Item, Kind, Map, Owned, Set, Shrunk};

use crate::ci_contract::{CiCheck, CiForgeInput, CiNeed, CiOutputs, CiRun, CiTarget};
use crate::contract::{
    Bounds, Change, ChangeState, Collection, CommitStatus, MergeWaiting, ObjectKind, Principal,
    Repo, Review, Revision, StagedMerge, Watched, valid_repo_name,
};
use crate::objects::hash_of;

/// The bounds forge was founded with.
pub const BOUNDS: Item<Bounds> = Item::new("bounds");
pub const REVIEW_REQUIRED: Set<String> = Set::new("review-required/");
/// Each repository's required statuses: a context and the reporter whose status it must be.
pub const STATUS_REQUIRED: Map<(String, String), Principal> = Map::new("status-required/");
pub const WRITES: Item<u64> = Item::new("writes");
/// One record per repository, by name.
pub const REPOS: Map<String, Repo> = Map::new("p/");
/// Index: every repository by its last activity, newest first.
pub const ACTIVITY: Set<(u64, String)> = Set::new("a/");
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
// Each repository's protected branches besides its head, which always is: no rebase moves
// one, no `DeleteBranch` deletes one, and where statuses are required no push moves one.
pub const PROTECTED: Set<(String, Vec<u8>)> = Set::new("b/");
// The programs that watch forge, each with the prefix it hears events under.
pub const WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("w/");
// How many notices forge posted in its changes' conversations, which names each one's id.
pub const NOTICES: Item<u64> = Item::new("notices");
// Every status a reporter gave a commit: by repository, commit, reporter and context.
pub const STATUSES: Map<(String, String, Principal, String), CommitStatus> = Map::new("s/");
// The archived repositories, by name. `ACTIVITY` holds none of them, so `Repos` lists none.
pub const ARCHIVED: Set<String> = Set::new("h/");
pub const REPOS_DEFAULTING_TO_OWNER: Set<String> = Set::new("d/");
pub const PLACES: Map<Vec<u8>, Place> = Map::new("e/");
pub const COLLECTION: Item<Collection> = Item::new("collection");
pub const KEPT: Set<(u64, Vec<u8>)> = Set::new("collect-kept/");
pub const FRONTIER: Set<(u64, Vec<u8>)> = Set::new("collect-frontier/");
pub const STAGED: Map<Vec<u8>, u64> = Map::new("collect-staged/");
// Every object forge holds, by oid: what a flush stored and what a mark walked.
pub const OBJECTS: Set<Vec<u8>> = Set::new("collect-objects/");
// Where the sweep of a marked collection goes on from.
pub const SWEPT: Item<Option<Vec<u8>>> = Item::new("collect-swept");
// A ref went while a collection ran or before the one it asked for began.
pub const COLLECT_AGAIN: Item<bool> = Item::new("collect-again");
pub const MERGE_LINE: Map<(String, Vec<u8>, u64), MergeWaiting> = Map::new("merge-line/");
pub const MERGE_PLACE: Map<(String, u64), (Vec<u8>, u64)> = Map::new("merge-place/");
pub const MERGE_STAGED: Map<(String, Vec<u8>), StagedMerge> = Map::new("merge-staged/");
pub const MERGE_BY_COMMIT: Map<(String, String), Vec<u8>> = Map::new("merge-commit/");
pub const MERGE_ASKS: Item<u64> = Item::new("merge-asks");
pub const MERGE_STAGING: Map<u64, (String, Vec<u8>)> = Map::new("merge-staging/");
pub const CI_LAST_RUN: Item<u64> = Item::new("ci-last-run");
pub const CI_LAST_CHECK: Item<u64> = Item::new("ci-last-check");
pub const CI_RUNS: Map<u64, CiRun> = Map::new("ci-runs/");
pub const CI_TARGETS: Map<u64, CiTarget> = Map::new("ci-targets/");
pub const CI_FORGE_INPUTS: Map<(u64, String), Vec<CiForgeInput>> = Map::new("ci-forge-inputs/");
pub const CI_CHECKS: Map<u64, CiCheck> = Map::new("ci-checks/");
pub const CI_BY_COMMIT: Set<(String, String, u64)> = Set::new("ci-by-commit/");
pub const CI_BY_RUN: Set<(u64, u64)> = Set::new("ci-by-run/");
pub const CI_BY_EVENT: Set<(String, Vec<u8>, u64)> = Set::new("ci-by-event/");
pub const CI_LINES: Set<(String, Vec<u8>, u64)> = Set::new("ci-lines/");
pub const CI_KEEP_STARTED: Set<u64> = Set::new("ci-keep-started/");
pub const CI_QUEUED_FOR: Set<(u64, u64)> = Set::new("ci-queued-for/");
pub const CI_MET: Map<u64, Vec<CiNeed>> = Map::new("ci-met/");
pub const CI_OUTPUTS: Map<u64, CiOutputs> = Map::new("ci-outputs/");
pub const CI_HOLDING: Set<(Vec<u8>, u64)> = Set::new("ci-holding/");
pub const CI_ASKING: Map<u64, u64> = Map::new("ci-asking/");
pub const CI_COMPUTE_RUNS: Map<u64, u64> = Map::new("ci-compute-runs/");

/// Where an object's entry lies in a pack blob Forge holds; an object with no place is the blob whose id is its oid.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Place {
    pub pack: BlobId,
    pub offset: u64,
    pub end: u64,
    pub kind: ObjectKind,
    pub len: u64,
    pub base: Option<BlobId>,
    pub depth: u64,
}

pub fn place_of(ctx: &QueryCtx, id: &Oid) -> Result<Option<Place>, Error> {
    PLACES.get(ctx, &id.as_bytes().to_vec())
}

pub(crate) fn storage(sentence: impl Into<String>) -> Error {
    Error::new(code::CORRUPT, sentence)
}

pub fn save_bounds(ctx: &ExecCtx, bounds: &Bounds) {
    BOUNDS.put(ctx, bounds);
}

pub fn load_bounds(ctx: &QueryCtx) -> Result<Bounds, Error> {
    BOUNDS
        .get(ctx)?
        .ok_or_else(|| Error::new(code::PROTOCOL, "the program was founded without bounds"))
}

pub fn repo_exists(ctx: &QueryCtx, name: &str) -> bool {
    REPOS.has(ctx, &name.to_owned())
}

pub fn load_repo(ctx: &QueryCtx, name: &str) -> Result<Repo, Error> {
    if !valid_repo_name(name) {
        return Err(invalid(format!(
            "{name:?} is not a repository name: choose a repository name using letters, digits, dots, underscores or hyphens"
        )));
    }
    REPOS
        .get(ctx, &name.to_owned())?
        .ok_or_else(|| not_found(format!("no repository named {name}")))
}

// Stores the record and moves it in the activity index, so the index holds exactly one row per
// repository that is not archived.
pub fn save_repo(ctx: &ExecCtx, name: &str, repo: &Repo) -> Result<(), Error> {
    if let Some(old) = REPOS.get(ctx, &name.to_owned())? {
        ACTIVITY.remove(ctx, &(newest_first(old.last_activity), name.to_owned()));
    }
    if !archived(ctx, name) {
        ACTIVITY.insert(ctx, &(newest_first(repo.last_activity), name.to_owned()));
    }
    REPOS.put(ctx, &name.to_owned(), repo);
    Ok(())
}

pub fn archived(ctx: &QueryCtx, name: &str) -> bool {
    ARCHIVED.has(ctx, &name.to_owned())
}

pub(crate) fn writes(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(WRITES.get(ctx)?.unwrap_or(0))
}

pub(crate) fn wrote(ctx: &ExecCtx) -> Result<(), Error> {
    WRITES.put(ctx, &(writes(ctx)? + 1));
    Ok(())
}

fn newest_first(height: u64) -> u64 {
    u64::MAX - height
}

pub fn repo_hash(repo: &Repo) -> Hash {
    hash_of(repo.hash)
}

pub fn ref_key(name: &str, reference: &[u8]) -> (String, Vec<u8>) {
    (name.to_owned(), reference.to_vec())
}

pub fn load_refs(ctx: &QueryCtx, name: &str, hash: Hash) -> Result<BTreeMap<Vec<u8>, Oid>, Error> {
    REFS.scan(ctx, REFS.prefix_of(&name.to_owned()))?
        .into_iter()
        .map(|((_, reference), bytes)| {
            let target = Oid::from_bytes(hash, &bytes).map_err(|error| {
                Error::new(code::PROTOCOL, format!("ref {reference:?} holds {error}"))
            })?;
            Ok((reference, target))
        })
        .collect()
}

pub fn load_ref(
    ctx: &QueryCtx,
    name: &str,
    reference: &[u8],
    hash: Hash,
) -> Result<Option<Oid>, Error> {
    REFS.get(ctx, &ref_key(name, reference))?
        .map(|bytes| Oid::from_bytes(hash, &bytes).map_err(|e| storage(e.to_string())))
        .transpose()
}

pub fn set_ref(ctx: &ExecCtx, name: &str, reference: &[u8], target: &Oid) -> Result<(), Error> {
    let key = ref_key(name, reference);
    let old = REFS.get(ctx, &key)?;
    remember_initial_ref(ctx, &key, &old);
    let head_moved = old.as_deref() != Some(target.as_bytes());
    REFS.put(ctx, &key, &target.as_bytes().to_vec());
    crate::collect::reached_bytes(ctx, &[old.as_deref(), Some(target.as_bytes())])?;
    moved(ctx, name, reference, old, Some(target.to_hex()))?;
    if head_moved {
        crate::watchers::heads_moved(ctx, name, reference, &target.to_hex())?;
        crate::line::target_moved(ctx, name, reference)?;
    }
    Ok(())
}

pub fn delete_ref(ctx: &ExecCtx, name: &str, reference: &[u8]) -> Result<(), Error> {
    let key = ref_key(name, reference);
    let old = REFS.get(ctx, &key)?;
    remember_initial_ref(ctx, &key, &old);
    REFS.remove(ctx, &key);
    crate::collect::reached_bytes(ctx, &[old.as_deref()])?;
    crate::collect::root_gone(ctx)?;
    moved(ctx, name, reference, old, None)?;
    crate::line::target_moved(ctx, name, reference)
}

fn remember_initial_ref(ctx: &ExecCtx, key: &(String, Vec<u8>), old: &Option<Vec<u8>>) {
    if !INITIAL_REF_TARGETS.has(ctx, key) {
        INITIAL_REF_TARGETS.put(ctx, key, old);
    }
}

fn moved(
    ctx: &ExecCtx,
    name: &str,
    reference: &[u8],
    old: Option<Vec<u8>>,
    new: Option<String>,
) -> Result<(), Error> {
    let hex =
        |bytes: Vec<u8>| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    let event = Watched::Moved {
        repo: name.to_owned(),
        reference: reference.to_vec(),
        old: old.map(hex),
        new,
        by: ctx.env().sender.clone(),
    };
    crate::watchers::tell(ctx, &event)
}

pub fn protected(ctx: &QueryCtx, name: &str, repo: &Repo, branch: &[u8]) -> bool {
    repo.settings.head == branch || PROTECTED.has(ctx, &ref_key(name, branch))
}

// At most `limit` open changes of the repository `name` that have `branch` as their source or
// their target: a branch one of them uses is not deleted.
pub fn open_changes_using(
    ctx: &ExecCtx,
    name: &str,
    branch: &[u8],
    limit: u64,
) -> Result<Vec<u64>, Error> {
    index_open_changes_by_source_once(ctx, name)?;
    index_open_changes_by_target_once(ctx, name)?;
    let key = (name.to_owned(), branch.to_vec());
    let mut using = Vec::new();
    for index in [OPEN_CHANGES_BY_SOURCE, OPEN_CHANGES_BY_TARGET] {
        let found = index.scan(ctx, index.prefix_of(&key).limit(limit))?;
        using.extend(found.into_iter().map(|(_, _, n)| n));
    }
    using.sort_unstable();
    using.dedup();
    using.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(using)
}

/// Resolving an op's endpoint reads consensus refs only, never objects.
pub fn resolve(ctx: &QueryCtx, name: &str, revision: &Revision, hash: Hash) -> Result<Oid, Error> {
    match revision {
        Revision::Oid(hex) => parse_oid(hash, hex),
        Revision::Ref(reference) => {
            if !gitcore::server::valid_ref_name(reference) {
                return Err(invalid(
                    "revision must name a full ref: supply the full ref name under refs/",
                ));
            }
            let missing = || {
                let shown = String::from_utf8_lossy(reference);
                not_found(format!("repository {name} has no ref {shown}"))
            };
            load_ref(ctx, name, reference, hash)?.ok_or_else(missing)
        }
    }
}

pub fn parse_oid(hash: Hash, hex: &str) -> Result<Oid, Error> {
    let oid = Oid::from_hex(hash, hex)
        .map_err(|_| invalid("oid has the wrong length or hex for this repo"))?;
    if oid.is_zero() {
        return Err(invalid("an object id cannot be zero"));
    }
    Ok(oid)
}

/// The number a new change of this repository takes. Issues would share it.
pub fn next_number(ctx: &QueryCtx, name: &str) -> Result<u64, Error> {
    next(NUMBERS.get(ctx, &name.to_owned())?.unwrap_or(0))
}

/// A counter one step on, refused rather than wrapped.
pub fn next(n: u64) -> Result<u64, Error> {
    n.checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "counter exhausted"))
}

pub fn load_change(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Change, Error> {
    CHANGES
        .get(ctx, &(repo.to_owned(), n))?
        .ok_or_else(|| not_found(format!("no change {repo}#{n}")))
}

/// Stores the change and keeps [`INVOLVED`] in step with it: its author and
/// every requested reviewer are involved; a reviewer taken off the request
/// stays involved only if they reviewed it. A new change claims its number.
pub fn save_change(ctx: &ExecCtx, repo: &str, change: &Change) -> Result<(), Error> {
    let row = (repo.to_owned(), change.n);
    let old = CHANGES.get(ctx, &row)?;
    if let Some(branch) = old.as_ref().and_then(open_source_branch) {
        OPEN_CHANGES_BY_SOURCE.remove(ctx, &(repo.to_owned(), branch.to_vec(), change.n));
    }
    if let Some(branch) = open_source_branch(change) {
        OPEN_CHANGES_BY_SOURCE.insert(ctx, &(repo.to_owned(), branch.to_vec(), change.n));
    }
    if let Some(branch) = old.as_ref().and_then(open_target_branch) {
        OPEN_CHANGES_BY_TARGET.remove(ctx, &(repo.to_owned(), branch.to_vec(), change.n));
    }
    if let Some(branch) = open_target_branch(change) {
        OPEN_CHANGES_BY_TARGET.insert(ctx, &(repo.to_owned(), branch.to_vec(), change.n));
    }
    match old {
        None => NUMBERS.put(ctx, &repo.to_owned(), &change.n),
        Some(old) => {
            let dropped: Vec<Principal> = old
                .reviewers
                .into_iter()
                .filter(|principal| {
                    !change.reviewers.contains(principal)
                        && *principal != change.author
                        && !has_reviewed(ctx, repo, change.n, principal)
                })
                .collect();
            for principal in dropped {
                INVOLVED.remove(ctx, &(principal, repo.to_owned(), change.n));
            }
        }
    }
    for principal in std::iter::once(&change.author).chain(&change.reviewers) {
        involve(ctx, principal, repo, change.n);
    }
    CHANGES.put(ctx, &row, change);
    crate::collect::reached(ctx, &crate::collect::change_roots(change))
}

pub fn index_open_changes_by_source_once(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    let name = repo.to_owned();
    if REPOS_WITH_OPEN_CHANGES_INDEXED.has(ctx, &name) {
        return Ok(());
    }
    for ((_, n), change) in CHANGES.scan(ctx, CHANGES.prefix_of(&name))? {
        if let Some(branch) = open_source_branch(&change) {
            OPEN_CHANGES_BY_SOURCE.insert(ctx, &(name.clone(), branch.to_vec(), n));
        }
    }
    REPOS_WITH_OPEN_CHANGES_INDEXED.insert(ctx, &name);
    Ok(())
}

pub fn index_open_changes_by_target_once(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    let name = repo.to_owned();
    if REPOS_WITH_OPEN_TARGETS_INDEXED.has(ctx, &name) {
        return Ok(());
    }
    for ((_, n), change) in CHANGES.scan(ctx, CHANGES.prefix_of(&name))? {
        if let Some(branch) = open_target_branch(&change) {
            OPEN_CHANGES_BY_TARGET.insert(ctx, &(name.clone(), branch.to_vec(), n));
        }
    }
    REPOS_WITH_OPEN_TARGETS_INDEXED.insert(ctx, &name);
    Ok(())
}

fn open_target_branch(change: &Change) -> Option<&[u8]> {
    (change.state == ChangeState::Open).then_some(change.into.as_slice())
}

fn open_source_branch(change: &Change) -> Option<&[u8]> {
    let open = change.state == ChangeState::Open;
    match &change.from {
        Revision::Ref(branch) if open => Some(branch),
        _ => None,
    }
}

pub fn involve(ctx: &ExecCtx, principal: &Principal, repo: &str, n: u64) {
    INVOLVED.insert(ctx, &(principal.clone(), repo.to_owned(), n));
}

fn has_reviewed(ctx: &QueryCtx, repo: &str, n: u64, principal: &Principal) -> bool {
    !ctx.scan(
        AUTHORED
            .prefix_of(&(repo.to_owned(), n, principal.clone()))
            .limit(1),
    )
    .is_empty()
}

pub fn save_review(ctx: &ExecCtx, repo: &str, n: u64, review: &Review) -> Result<(), Error> {
    REVIEWS.put(ctx, &(repo.to_owned(), n, review.id), review);
    AUTHORED.insert(ctx, &(repo.to_owned(), n, review.author.clone(), review.id));
    involve(ctx, &review.author, repo, n);
    crate::collect::reached(ctx, &crate::collect::review_roots(review))
}

pub fn load_review(ctx: &QueryCtx, repo: &str, n: u64, id: u64) -> Result<Review, Error> {
    REVIEWS
        .get(ctx, &(repo.to_owned(), n, id))?
        .ok_or_else(|| storage("authored review missing"))
}

impl Kind for Review {
    const KIND: &'static str = "forge.review";
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Authorship {
    pub author: Principal,
    // how many times the author's side of the change was reshaped
    pub rev: u64,
}

impl Kind for Authorship {
    const KIND: &'static str = "forge.change";
}

// The authorship of change `n` of `repo`, written again: a no-op for a change that has none.
pub fn reshaped(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let at = (repo.to_owned(), n);
    if let Some(mut authorship) = AUTHORSHIP.get(ctx, &at)? {
        authorship.rev += 1;
        AUTHORSHIP.put(ctx, &at, &authorship);
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Custody {
    pub owner: Principal,
    // how many ops the repository's policy decided
    pub rev: u64,
}

impl Kind for Custody {
    const KIND: &'static str = "forge.repo";
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct SettingsCustody {
    pub owner: Principal,
    pub rev: u64,
}

impl Kind for SettingsCustody {
    const KIND: &'static str = "forge.settings";
}

pub fn kept(ctx: &ExecCtx, repo: &str, changes_settings: bool) -> Result<(), Error> {
    let at = repo.to_owned();
    let settings = match changes_settings {
        true => SETTINGS_CUSTODY.get(ctx, &at)?,
        false => None,
    };
    if let Some(mut custody) = settings {
        custody.rev += 1;
        SETTINGS_CUSTODY.put(ctx, &at, &custody);
        return Ok(());
    }
    if let Some(mut custody) = CUSTODY.get(ctx, &at)? {
        custody.rev += 1;
        CUSTODY.put(ctx, &at, &custody);
    }
    Ok(())
}
