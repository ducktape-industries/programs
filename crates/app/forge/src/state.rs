//! Reads and writes over the tables the contract declares (`contract/src/tables.rs`): the records,
//! the indexes over them and the counters. Git objects are not here: an object's blob id is
//! its oid (`objects`). People are [`Principal`]s: accounts.

use std::collections::BTreeMap;

use ::program::{Error, code};
use ::program::{ExecCtx, QueryCtx, invalid, not_found};
use gitcore::{Hash, Oid};
use store::KeyCodec;

use crate::objects::hash_of;
use crate::{
    Bounds, Change, ChangeState, Principal, Repo, Review, Revision, Watched, valid_repo_name,
};
pub use forge_contract::tables::*;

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

pub(crate) fn bounded(ctx: &QueryCtx, limit: u64) -> Result<u64, Error> {
    if limit == 0 {
        return Err(invalid("limit is at least 1"));
    }
    Ok(limit.min(load_bounds(ctx)?.push_walk))
}

pub fn repo_exists(ctx: &QueryCtx, name: &str) -> bool {
    REPOS.has(ctx, &name.to_owned())
}

pub fn load_repo(ctx: &QueryCtx, name: &str) -> Result<Repo, Error> {
    if !valid_repo_name(name) {
        return Err(invalid(format!(
            "{name:?} is not a repository name. {}",
            crate::REPO_NAME_RULE
        )));
    }
    REPOS.get(ctx, &name.to_owned())?.ok_or_else(|| {
        not_found(format!(
            "there is no repository named {name}: forge_repos lists them"
        ))
    })
}

// Stores the record and moves it in the activity index, so the index holds exactly one row per
// repository that is not archived.
pub fn save_repo(ctx: &ExecCtx, name: &str, repo: &Repo) -> Result<(), Error> {
    let old = REPOS.get(ctx, &name.to_owned())?;
    let from = old
        .map(|old| activity_row(name, &old))
        .filter(|row| ACTIVITY.has(ctx, row));
    let to = (!archived(ctx, name)).then(|| activity_row(name, repo));
    crate::listing::moved(ctx, name, from.as_ref(), to.as_ref())?;
    if let Some(row) = &from {
        ACTIVITY.remove(ctx, row);
    }
    if let Some(row) = &to {
        ACTIVITY.insert(ctx, row);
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

pub(crate) type ActivityRow = (u64, String);

pub(crate) fn activity_row(name: &str, repo: &Repo) -> ActivityRow {
    let newest_first = u64::MAX - repo.last_activity;
    (newest_first, name.to_owned())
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

pub fn holds_ref(ctx: &QueryCtx, name: &str, reference: &[u8]) -> bool {
    REFS.has(ctx, &ref_key(name, reference))
}

pub(crate) fn refs_starting(name: &str, prefix: &[u8]) -> Vec<u8> {
    let mut start = REFS.key(&name.to_owned());
    let escaped = prefix.to_vec().key_bytes();
    let its_end = escaped.len() - 2;
    start.extend_from_slice(&escaped[..its_end]);
    start
}

pub(crate) fn first_ref_under(
    ctx: &QueryCtx,
    name: &str,
    prefix: &[u8],
) -> Result<Option<Vec<u8>>, Error> {
    let under = ::program::Range::prefix(refs_starting(name, prefix)).limit(1);
    let found = REFS.scan(ctx, under)?.pop();
    Ok(found.map(|((_, reference), _)| reference))
}

pub fn set_ref(ctx: &ExecCtx, name: &str, reference: &[u8], target: &Oid) -> Result<(), Error> {
    let key = ref_key(name, reference);
    let old = REFS.get(ctx, &key)?;
    remember_initial_ref(ctx, &key, &old);
    let head_moved = old.as_deref() != Some(target.as_bytes());
    crate::listing::ref_moves(ctx, name, reference, old.is_some(), true)?;
    REFS.put(ctx, &key, &target.as_bytes().to_vec());
    crate::roots::ref_moves(ctx, name, reference, old.as_deref(), Some(target))?;
    moved(ctx, name, reference, old, Some(target.to_hex()))?;
    if head_moved {
        crate::placing::queue(ctx, target)?;
        crate::watchers::heads_moved(ctx, name, reference, &target.to_hex())?;
        crate::line::target_moved(ctx, name, reference)?;
    }
    Ok(())
}

pub fn delete_ref(ctx: &ExecCtx, name: &str, reference: &[u8]) -> Result<(), Error> {
    let key = ref_key(name, reference);
    let old = REFS.get(ctx, &key)?;
    remember_initial_ref(ctx, &key, &old);
    crate::listing::ref_moves(ctx, name, reference, old.is_some(), false)?;
    REFS.remove(ctx, &key);
    crate::roots::ref_moves(ctx, name, reference, old.as_deref(), None)?;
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
                return Err(invalid(format!(
                    "a revision names a ref whole, like refs/heads/main for a branch or refs/tags/v1 for a tag, not {:?}",
                    String::from_utf8_lossy(reference)
                )));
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
    let oid = Oid::from_hex(hash, hex).map_err(|_| {
        let digits = hash.zero().to_hex().len();
        invalid(format!(
            "{hex:?} is not a full object id of this repository: give all {digits} hex digits, as Refs, Log and Change answer them"
        ))
    })?;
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
    CHANGES.get(ctx, &(repo.to_owned(), n))?.ok_or_else(|| {
        not_found(format!(
            "{repo} has no change {n}: forge_changes lists its changes"
        ))
    })
}

/// Stores the change and keeps [`INVOLVED`] in step with it: its author and
/// every requested reviewer are involved; a reviewer taken off the request
/// stays involved only if they reviewed it. A new change claims its number.
pub fn save_change(ctx: &ExecCtx, repo: &str, change: &Change) -> Result<(), Error> {
    let row = (repo.to_owned(), change.n);
    let old = CHANGES.get(ctx, &row)?;
    let was_open = old.as_ref().and_then(open_source_branch).is_some();
    let is_open = open_source_branch(change).is_some();
    crate::listing::change_moves(ctx, repo, was_open, is_open)?;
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
    index_merged_source(ctx, repo, change);
    crate::change_lists::moved(ctx, repo, old.as_ref(), change);
    crate::finding::change_named(ctx, repo, old.as_ref(), change);
    crate::roots::change_moves(ctx, repo, old.as_ref(), change)?;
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
    Ok(())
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

pub fn index_merged_sources_once(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    let name = repo.to_owned();
    if REPOS_WITH_MERGED_SOURCES_INDEXED.has(ctx, &name) {
        return Ok(());
    }
    for (_, change) in CHANGES.scan(ctx, CHANGES.prefix_of(&name))? {
        index_merged_source(ctx, repo, &change);
    }
    REPOS_WITH_MERGED_SOURCES_INDEXED.insert(ctx, &name);
    Ok(())
}

fn index_merged_source(ctx: &ExecCtx, repo: &str, change: &Change) {
    if change.state != ChangeState::Merged {
        return;
    }
    let (Revision::Ref(branch), Some(heads)) = (&change.from, &change.merged_heads) else {
        return;
    };
    if let Some(head) = crate::held::oid_from_hex(&heads.source) {
        MERGED_SOURCES.insert(ctx, &(repo.to_owned(), branch.clone(), head.to_hex()));
    }
}

fn open_target_branch(change: &Change) -> Option<&[u8]> {
    (change.state == ChangeState::Open).then_some(change.into.as_slice())
}

pub(crate) fn open_source_branch(change: &Change) -> Option<&[u8]> {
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

pub fn save_review(
    ctx: &ExecCtx,
    repo: &str,
    change: &Change,
    review: &Review,
) -> Result<(), Error> {
    let n = change.n;
    REVIEWS.put(ctx, &(repo.to_owned(), n, review.id), review);
    AUTHORED.insert(ctx, &(repo.to_owned(), n, review.author.clone(), review.id));
    involve(ctx, &review.author, repo, n);
    crate::roots::reviewed(ctx, repo, change, review)
}

pub fn review_asked(ctx: &QueryCtx, repo: &str, n: u64, id: u64) -> Result<Review, Error> {
    load_change(ctx, repo, n)?;
    REVIEWS
        .get(ctx, &(repo.to_owned(), n, id))?
        .ok_or_else(|| not_found(format!("change {repo}#{n} has no review {id}")))
}

pub fn load_review(ctx: &QueryCtx, repo: &str, n: u64, id: u64) -> Result<Review, Error> {
    REVIEWS
        .get(ctx, &(repo.to_owned(), n, id))?
        .ok_or_else(|| storage("authored review missing"))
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
