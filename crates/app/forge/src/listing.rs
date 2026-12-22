//! What forge's listings read of each repository, kept as it moves: whose it is by the ownership
//! role's record, how many branches, tags and open changes it has, and how many repositories are
//! not archived. A repository from before this index is indexed by its next write or `IndexRepos`.
use ::program::{Error, ExecCtx, Principal, QueryCtx, wrong_state};
use ownership_contract::{KeyEvent, Party, acting_account, owner_of, recorded_owner};
use store::Listing;

use crate::state::{
    ACTIVITY, ActivityRow, CHANGES, CUSTODY, IndexWalk, OPEN_CHANGES_BY_SOURCE, REFS, REPO_COUNT,
    REPO_INDEX, REPOS, REPOS_BY_OWNER, REPOS_INDEXED, REPOS_WITH_OPEN_CHANGES_INDEXED, RepoCounts,
    RepoIndex, activity_row, load_repo, open_source_branch, wrote,
};
use crate::{Op, PageResponse, Repo};

fn deliver() -> Vec<u8> {
    let event = KeyEvent::Transferred { key: Vec::new() };
    abi::encode(&Op::Transferred { event })[..1].to_vec()
}

fn listed_as(ctx: &QueryCtx, party: Party) -> Result<Party, Error> {
    let account = acting_account(ctx, &party)?;
    Ok(account.map_or(party, Party::Account))
}

fn owner_now(ctx: &QueryCtx, name: &str, repo: &Repo) -> Result<Party, Error> {
    let recorded = recorded_owner(ctx, CUSTODY.key(&name.to_owned()))?;
    let owner = recorded.unwrap_or_else(|| owner_of(&repo.owner, &ctx.env().program));
    listed_as(ctx, owner)
}

fn owners_row(owner: &Party, (activity, name): &ActivityRow) -> (Vec<u8>, u64, String) {
    (abi::encode(owner), *activity, name.clone())
}

fn count_of<'c>(counts: &'c mut RepoCounts, reference: &[u8]) -> Option<&'c mut u64> {
    if reference.starts_with(b"refs/heads/") {
        return Some(&mut counts.branches);
    }
    if reference.starts_with(b"refs/tags/") {
        return Some(&mut counts.tags);
    }
    None
}

fn counted(ctx: &QueryCtx, name: &str) -> Result<RepoCounts, Error> {
    let at = name.to_owned();
    let mut counts = RepoCounts::default();
    for ((_, reference), _) in REFS.scan(ctx, REFS.prefix_of(&at))? {
        if let Some(count) = count_of(&mut counts, &reference) {
            *count += 1;
        }
    }
    counts.open_changes = match REPOS_WITH_OPEN_CHANGES_INDEXED.has(ctx, &at) {
        true => {
            let open = OPEN_CHANGES_BY_SOURCE.prefix_of(&at);
            OPEN_CHANGES_BY_SOURCE.scan(ctx, open)?.len() as u64
        }
        false => {
            let every = CHANGES.scan(ctx, CHANGES.prefix_of(&at))?;
            let from_a_branch = every
                .iter()
                .filter(|(_, change)| open_source_branch(change).is_some());
            from_a_branch.count() as u64
        }
    };
    Ok(counts)
}

pub(crate) fn counts(ctx: &QueryCtx, name: &str) -> Result<RepoCounts, Error> {
    match REPO_INDEX.get(ctx, &name.to_owned())? {
        Some(index) => Ok(index.counts),
        None => counted(ctx, name),
    }
}

pub(crate) fn created(ctx: &ExecCtx, name: &str, creator: &Principal) -> Result<(), Error> {
    let index = RepoIndex {
        owner: listed_as(ctx, owner_of(creator, &ctx.env().program))?,
        counts: RepoCounts::default(),
    };
    REPO_INDEX.put(ctx, &name.to_owned(), &index);
    Ok(())
}

fn index(ctx: &ExecCtx, name: &str) -> Result<RepoIndex, Error> {
    let at = name.to_owned();
    if let Some(index) = REPO_INDEX.get(ctx, &at)? {
        return Ok(index);
    }
    let repo = load_repo(ctx, name)?;
    let index = RepoIndex {
        owner: owner_now(ctx, name, &repo)?,
        counts: counted(ctx, name)?,
    };
    REPO_INDEX.put(ctx, &at, &index);
    let row = activity_row(name, &repo);
    if ACTIVITY.has(ctx, &row) {
        REPOS_BY_OWNER.insert(ctx, &owners_row(&index.owner, &row));
        REPO_COUNT.update(ctx, |repos| *repos += 1)?;
    }
    Ok(index)
}

// The repository leaves its row of the activity index for another, or enters or leaves the index.
pub(crate) fn moved(
    ctx: &ExecCtx,
    name: &str,
    from: Option<&ActivityRow>,
    to: Option<&ActivityRow>,
) -> Result<(), Error> {
    let owner = index(ctx, name)?.owner;
    if let Some(row) = from {
        REPOS_BY_OWNER.remove(ctx, &owners_row(&owner, row));
    }
    if let Some(row) = to {
        REPOS_BY_OWNER.insert(ctx, &owners_row(&owner, row));
    }
    match (from.is_some(), to.is_some()) {
        (false, true) => REPO_COUNT.update(ctx, |repos| *repos += 1).map(drop),
        (true, false) => REPO_COUNT.update(ctx, |repos| *repos -= 1).map(drop),
        (true, true) | (false, false) => Ok(()),
    }
}

fn stepped(count: &mut u64, was: bool, is: bool) {
    match (was, is) {
        (false, true) => *count += 1,
        (true, false) => *count -= 1,
        (true, true) | (false, false) => {}
    }
}

// Asked before the ref's row is written: an index made here reads the rows as they stood.
pub(crate) fn ref_moves(
    ctx: &ExecCtx,
    name: &str,
    reference: &[u8],
    was: bool,
    is: bool,
) -> Result<(), Error> {
    if was == is {
        return Ok(());
    }
    let mut index = index(ctx, name)?;
    if let Some(count) = count_of(&mut index.counts, reference) {
        stepped(count, was, is);
        REPO_INDEX.put(ctx, &name.to_owned(), &index);
    }
    Ok(())
}

// Asked before the change's rows are written, as `ref_moves` is.
pub(crate) fn change_moves(ctx: &ExecCtx, name: &str, was: bool, is: bool) -> Result<(), Error> {
    if was == is {
        return Ok(());
    }
    let mut index = index(ctx, name)?;
    stepped(&mut index.counts.open_changes, was, is);
    REPO_INDEX.put(ctx, &name.to_owned(), &index);
    Ok(())
}

fn read_owner_again(ctx: &ExecCtx, name: &str, repo: &Repo) -> Result<(), Error> {
    let at = name.to_owned();
    let Some(kept) = REPO_INDEX.get(ctx, &at)? else {
        return index(ctx, name).map(drop);
    };
    let owner = owner_now(ctx, name, repo)?;
    if owner == kept.owner {
        return Ok(());
    }
    let row = activity_row(name, repo);
    if ACTIVITY.has(ctx, &row) {
        REPOS_BY_OWNER.remove(ctx, &owners_row(&kept.owner, &row));
        REPOS_BY_OWNER.insert(ctx, &owners_row(&owner, &row));
    }
    REPO_INDEX.put(ctx, &at, &RepoIndex { owner, ..kept });
    wrote(ctx)
}

pub(crate) fn heard(ctx: &ExecCtx, event: KeyEvent) -> Result<(), Error> {
    let KeyEvent::Transferred { key } = event;
    if !CUSTODY.owns(&key) {
        return Ok(());
    }
    let name = CUSTODY.key_of(&key)?;
    let repo = load_repo(ctx, &name)?;
    read_owner_again(ctx, &name, &repo)
}

// An owner kept from before ownership told forge of hand-overs may be out of date, so the walk that
// has it begin starts over from the first repository, whatever an earlier one reached.
pub(crate) fn index_repos(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let limit = crate::collect::bounded(ctx, limit)?;
    let walked = match ownership_contract::watch(ctx, deliver())? {
        true => None,
        false => REPOS_INDEXED.get(ctx)?,
    };
    let after = match walked {
        Some(IndexWalk::Done) => return Ok(true),
        Some(IndexWalk::After(after)) => Some(after),
        None => None,
    };
    let batch = REPOS.batch(ctx, after.as_deref(), limit)?;
    for (name, repo) in &batch.rows {
        read_owner_again(ctx, name, repo)?;
    }
    let done = batch.next.is_none();
    let walk = batch.next.map_or(IndexWalk::Done, IndexWalk::After);
    REPOS_INDEXED.put(ctx, &walk);
    Ok(done)
}

fn every_repo_is_indexed(ctx: &QueryCtx) -> Result<(), Error> {
    match REPOS_INDEXED.get(ctx)? {
        Some(IndexWalk::Done) => Ok(()),
        Some(IndexWalk::After(_)) | None => Err(wrong_state(
            "forge's repositories are not all indexed yet: send IndexRepos until it answers that it is done",
        )),
    }
}

pub(crate) fn count(ctx: &QueryCtx) -> Result<u64, Error> {
    every_repo_is_indexed(ctx)?;
    Ok(REPO_COUNT.get(ctx)?.unwrap_or(0))
}

pub(crate) fn owned(
    ctx: &QueryCtx,
    owner: &Party,
    listing: &Listing,
) -> Result<PageResponse<String>, Error> {
    every_repo_is_indexed(ctx)?;
    let owner = abi::encode(&listed_as(ctx, owner.clone())?);
    Ok(REPOS_BY_OWNER
        .page_of(ctx, &owner, listing)?
        .map(|(_, _, name)| name))
}
