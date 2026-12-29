//! One path boundary for sealed files. The folder decides which devices hold this epoch:
//! a group's MLS members or the registrations of a personal folder's account.
pub(crate) mod personal;
pub(crate) mod updates;
pub use files_contract::sealed::{EPOCH, WRAP};
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, Principal, ProgramId, QueryCtx, Range, invalid,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use abi::open::Open;
use ownership_contract::{PolicyId, Writers};

use crate::commit::ReadBy;
use crate::objects::{At, Folders};
use crate::paths::{change_path, join, segments};
use crate::state::{BESIDE, CHAIN, GUARDED, HEAD, PERSONAL, SEALED, TOUCHED};
use crate::{Change, Layout, Node, SealedFolder, SealedState, SealedTo};

use mls_groups::{Admits, Asked};
pub(crate) use mls_groups::{commits, generation, key_packages, publish_key_packages, welcome};

pub(crate) const ANY_FOLDER: Admits = Admits::PeopleAndNodes;

fn admits(layout: &Layout) -> Admits {
    match layout {
        Layout::Company => Admits::PeopleAndNodes,
        Layout::Shared => Admits::People,
    }
}

const NAME_ID: usize = 64;

fn ownership_role(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(abi::role::OWNERSHIP)?.clone())
}

fn policy(ctx: &QueryCtx, id: PolicyId) -> Result<ownership_contract::Policy, Error> {
    let ownership = ownership_role(ctx)?;
    let mut id = id;
    let mut seen = BTreeSet::from([id]);
    loop {
        let asked = ownership_contract::Query::Policy { id };
        let found = match ctx
            .query::<ownership_contract::Query, ownership_contract::Reply>(&ownership, &asked)?
        {
            ownership_contract::Reply::Policy(found) => found,
            other => return Err(unexpected_reply(&ownership, "Policy", &other)),
        };
        let Some(found) = found else {
            return Err(not_found(format!("ownership holds no policy #{id}")));
        };
        match found.switched_to {
            Some(next) if seen.insert(next) => id = next,
            _ => return Ok(found),
        }
    }
}

fn party(
    ctx: &QueryCtx,
    party: &ownership_contract::Party,
    into: &mut BTreeSet<AccountNumber>,
) -> Result<(), Error> {
    match party {
        ownership_contract::Party::Account(_) | ownership_contract::Party::Group(_) => {
            into.extend(ownership_contract::accounts_of(ctx, party)?);
            Ok(())
        }
        other => Err(unauthorized(format!(
            "{other} is no person: a sealed folder's readers are people"
        ))),
    }
}

fn people(ctx: &QueryCtx, id: PolicyId, into: &mut BTreeSet<AccountNumber>) -> Result<(), Error> {
    let policy = policy(ctx, id)?;
    party(ctx, &policy.owner, into)?;
    match &policy.write {
        Writers::Anyone => Err(invalid(format!(
            "policy #{id} lets anyone in: a folder anyone reads is not sealed"
        ))),
        Writers::Owner => Ok(()),
        Writers::Listed(parties) => {
            for listed in parties {
                party(ctx, listed, into)?;
            }
            Ok(())
        }
    }
}

fn readers(ctx: &QueryCtx, sealed: &SealedFolder) -> Result<BTreeSet<AccountNumber>, Error> {
    let mut readers = BTreeSet::new();
    people(ctx, sealed.read, &mut readers)?;
    people(ctx, sealed.recover, &mut readers)?;
    Ok(readers)
}

fn revision(ctx: &QueryCtx, sealed: &SealedFolder) -> Result<u64, Error> {
    let ownership = ownership_role(ctx)?;
    let mut newest = 0;
    for id in [sealed.read, sealed.recover] {
        let asked = ownership_contract::Query::Revision { policy: id };
        let stamp = match ctx
            .query::<ownership_contract::Query, ownership_contract::Reply>(&ownership, &asked)?
        {
            ownership_contract::Reply::Revision(stamp) => stamp,
            other => return Err(unexpected_reply(&ownership, "Revision", &other)),
        };
        let stamp = stamp.ok_or_else(|| not_found(format!("ownership holds no policy #{id}")))?;
        newest = newest.max(stamp);
    }
    Ok(newest)
}

fn behind(
    ctx: &QueryCtx,
    folder: &str,
    sealed: &SealedFolder,
    group: &mls_groups::Group,
) -> Result<Option<String>, Error> {
    if group.behind {
        return Ok(Some(format!(
            "commit first: {folder}'s readers or a device of its group moved since its last commit"
        )));
    }
    if revision(ctx, sealed)? > sealed.revision {
        return Ok(Some(format!(
            "commit first: {folder}'s read or recover policy changed since its last commit"
        )));
    }
    if let Some(account) = mls_groups::left::<Asked>(ctx, folder, group)? {
        return Ok(Some(format!(
            "commit first: a key or a device entry of account {account} stopped acting for it since {folder}'s last commit"
        )));
    }
    Ok(None)
}

pub(crate) enum Seal {
    Mls(SealedFolder),
    Personal(crate::delivery::Personal),
}

pub(crate) fn at(ctx: &QueryCtx, path: &str) -> Result<Option<Seal>, Error> {
    let path = path.to_owned();
    if let Some(group) = SEALED.get(ctx, &path)? {
        return Ok(Some(Seal::Mls(group)));
    }
    Ok(PERSONAL.get(ctx, &path)?.map(Seal::Personal))
}

fn sealed_at_or_above(
    ctx: &QueryCtx,
    segments: &[String],
) -> Result<Option<(String, Seal)>, Error> {
    for len in (1..=segments.len()).rev() {
        let path = join(&segments[..len]);
        if let Some(sealed) = at(ctx, &path)? {
            return Ok(Some((path, sealed)));
        }
    }
    Ok(None)
}

pub(crate) fn is_beneath_one(ctx: &QueryCtx, segments: &[String]) -> Result<bool, Error> {
    let above = segments.split_last().map_or(segments, |(_, above)| above);
    Ok(sealed_at_or_above(ctx, above)?.is_some())
}

pub(crate) fn is_personal(ctx: &QueryCtx, segments: &[String]) -> Result<bool, Error> {
    let over = sealed_at_or_above(ctx, segments)?;
    Ok(matches!(over, Some((_, Seal::Personal(_)))))
}

/// Whether a path is, or is in, a folder that was sealed once and is closed: what it ever held is
/// named by name ids, and nothing is sealed there now.
pub(crate) fn was_sealed(ctx: &QueryCtx, path: &[String]) -> Result<bool, Error> {
    let ids = path.iter().rev().take_while(|name| name_id(name)).count();
    let folder = &path[..path.len() - ids];
    let mut held = TOUCHED.key(&());
    held.extend_from_slice(join(folder).as_bytes());
    held.push(b'/');
    let Some((first, _)) = TOUCHED.scan(ctx, Range::prefix(held).limit(1))?.pop() else {
        return Ok(false);
    };
    let by_id = segments(&first)?
        .get(folder.len())
        .is_some_and(|name| name_id(name));
    Ok(by_id && sealed_at_or_above(ctx, path)?.is_none())
}

fn sealed_beneath(ctx: &QueryCtx, segments: &[String]) -> Result<bool, Error> {
    let path = join(segments);
    for mut beneath in [SEALED.key(&()), PERSONAL.key(&())] {
        beneath.extend_from_slice(path.as_bytes());
        beneath.push(b'/');
        if !ctx.scan(Range::prefix(beneath).limit(1)).is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn sealed_of(ctx: &QueryCtx, path: &str) -> Result<(String, SealedFolder), Error> {
    let folder = folder_of(path)?;
    match at(ctx, &folder)? {
        Some(Seal::Mls(sealed)) => Ok((folder, sealed)),
        Some(Seal::Personal(_)) => Err(wrong_state("a personal folder does not use MLS")),
        None => Err(not_found(format!("{folder} is no sealed folder"))),
    }
}

fn empty_guarded(ctx: &QueryCtx, path: &str) -> Result<Vec<String>, Error> {
    let segments = change_path(path)?;
    let folder = join(&segments);
    if !GUARDED.has(ctx, &folder) {
        return Err(wrong_state(format!(
            "{folder} keeps no guard of its own: guard it first, so its write policy decides who writes it sealed"
        )));
    }
    let overlaps = sealed_at_or_above(ctx, &segments)?.is_some() || sealed_beneath(ctx, &segments)?;
    if overlaps {
        return Err(wrong_state(format!(
            "{folder} is in a sealed folder or holds one: one group decides a path"
        )));
    }
    let root = HEAD.get(ctx)?.map(|row| row.root);
    let node = match &root {
        Some(root) => Folders::of(ctx).node(root, &segments, At::Head)?,
        None => None,
    };
    match node {
        Some(Node::Dir { entries: 0, .. }) => {}
        Some(Node::Dir { .. }) => {
            return Err(wrong_state(format!(
                "{folder} holds files already: seal an empty folder and write into it sealed"
            )));
        }
        Some(other) => {
            return Err(invalid(format!(
                "{folder} is a {}, not a folder",
                other.kind()
            )));
        }
        None => return Err(not_found(format!("no folder is at {folder}"))),
    }
    Ok(segments)
}

pub(crate) fn seal_folder(
    ctx: &ExecCtx,
    path: String,
    read: PolicyId,
    recover: PolicyId,
    audit: PolicyId,
    layout: Layout,
) -> Result<(), Error> {
    let segments = empty_guarded(ctx, &path)?;
    let folder = join(&segments);
    policy(ctx, audit)?;
    let sealed = SealedFolder {
        read,
        recover,
        audit,
        layout,
        revision: 0,
    };
    let group_id = crate::group_id(&ctx.env().chain_id, &folder);
    mls_groups::found::<Asked>(ctx, &folder, &ctx.env().program, group_id, || {
        let readers = readers(ctx, &sealed)?;
        if admits(&sealed.layout) == Admits::People {
            for account in &readers {
                mls_groups::person::<Asked>(ctx, *account)?;
            }
        }
        Ok(readers.into_iter().collect())
    })?;
    let revision = revision(ctx, &sealed)?;
    SEALED.put(ctx, &folder, &SealedFolder { revision, ..sealed });
    crate::guards::touch(ctx, &segments)
}

pub(crate) fn commit_folder(
    ctx: &ExecCtx,
    path: String,
    commit: Vec<u8>,
    welcome: Option<Vec<u8>>,
    chain: Vec<u8>,
) -> Result<(), Error> {
    let (folder, sealed) = sealed_of(ctx, &path)?;
    if chain.is_empty() {
        return Err(invalid(
            "a folder's commit carries the key of the epoch it leaves, sealed under the one it opens",
        ));
    }
    let epoch = mls_groups::group_of(ctx, &folder)?.epoch;
    let admitted = admits(&sealed.layout);
    mls_groups::commit::<Asked>(
        ctx,
        &folder,
        &ctx.env().program,
        || readers(ctx, &sealed),
        admitted,
        commit,
        welcome,
    )?;
    CHAIN.put(ctx, &(folder.clone(), epoch + 1), &chain);
    let revision = revision(ctx, &sealed)?;
    SEALED.put(ctx, &folder, &SealedFolder { revision, ..sealed });
    Ok(())
}

fn names(folder: &str, sealed: &[u8], key: &[u8]) -> Result<(), Error> {
    match sealed == key {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "{folder} is sealed under another key than the one this names: read it again"
        ))),
    }
}

fn make(ctx: &ExecCtx, path: &str, read_by: ReadBy) -> Result<(), Error> {
    let changes = vec![Change::Mkdir { path: path.into() }];
    plain(ctx, &changes)?;
    crate::commit::commit(ctx, ctx.sender()?, None, String::new(), changes, read_by)?;
    crate::guards::guard(ctx, path.into())
}

pub(crate) fn beside(ctx: &QueryCtx, path: &str) -> Result<Option<String>, Error> {
    let Some((started, group_id)) = BESIDE.get(ctx, &folder_of(path)?)? else {
        return Ok(None);
    };
    if SEALED.get(ctx, &started)?.is_none() {
        return Ok(None);
    }
    let same = mls_groups::group_of(ctx, &started)?.group_id == group_id;
    Ok(same.then_some(started))
}

pub(crate) fn seal_beside(
    ctx: &ExecCtx,
    path: String,
    key: Vec<u8>,
    to: String,
) -> Result<(), Error> {
    let (folder, sealed) = sealed_of(ctx, &path)?;
    names(&folder, &mls_groups::group_of(ctx, &folder)?.group_id, &key)?;
    if let Some(started) = beside(ctx, &folder)? {
        return Err(wrong_state(format!(
            "{started} was started in place of {folder} already"
        )));
    }
    crate::guards::touch(ctx, &change_path(&folder)?)?;
    let to = folder_of(&to)?;
    let readers = readers(ctx, &sealed)?.into_iter().collect();
    make(ctx, &to, ReadBy::Only(readers))?;
    let SealedFolder {
        read,
        recover,
        audit,
        layout,
        ..
    } = sealed;
    seal_folder(ctx, to.clone(), read, recover, audit, layout)?;
    let started = mls_groups::group_of(ctx, &to)?.group_id;
    BESIDE.put(ctx, &folder, &(to, started));
    Ok(())
}

pub(crate) fn close(
    ctx: &ExecCtx,
    writer: Principal,
    path: String,
    key: Vec<u8>,
) -> Result<(), Error> {
    let folder = folder_of(&path)?;
    let sealed = at(ctx, &folder)?.ok_or_else(|| {
        not_found(format!(
            "{folder} is no sealed folder, or is closed already"
        ))
    })?;
    let named = match &sealed {
        Seal::Mls(_) => mls_groups::group_of(ctx, &folder)?.group_id,
        Seal::Personal(personal) => personal::owned(ctx, personal)?.verifier.clone(),
    };
    names(&folder, &named, &key)?;
    let head = HEAD.get(ctx)?.map(|row| row.id);
    let gone = vec![Change::Remove {
        path: folder.clone(),
    }];
    let read_by = match &sealed {
        Seal::Mls(_) => ReadBy::Anyone,
        Seal::Personal(_) => ReadBy::PersonalFolderItself,
    };
    crate::commit::commit(ctx, writer, head, String::new(), gone, read_by)?;
    match sealed {
        Seal::Mls(_) => {
            mls_groups::end(ctx, &folder)?;
            SEALED.remove(ctx, &folder);
            BESIDE.remove(ctx, &folder);
        }
        Seal::Personal(personal) => personal::forget(ctx, &folder, &personal)?,
    }
    for (link, _) in CHAIN.scan(ctx, CHAIN.prefix_of(&folder))? {
        CHAIN.remove(ctx, &link);
    }
    Ok(())
}

pub(crate) fn rejoin(ctx: &ExecCtx, path: String) -> Result<(), Error> {
    let (folder, _) = sealed_of(ctx, &path)?;
    mls_groups::rejoin(ctx, &folder)
}

fn name_id(segment: &str) -> bool {
    let hex = |byte: &u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte);
    segment.len() == NAME_ID && segment.as_bytes().iter().all(hex)
}

fn inside(folder: &[String], path: &str) -> Result<(), Error> {
    let segments = change_path(path)?;
    let below = segments.len() > folder.len() && segments.starts_with(folder);
    if !below {
        return Err(invalid(format!(
            "{path} is not below the sealed folder {}",
            join(folder)
        )));
    }
    if let Some(name) = segments[folder.len()..].iter().find(|name| !name_id(name)) {
        return Err(invalid(format!(
            "{name} in {path} is no name id: below a sealed folder each name is {NAME_ID} lowercase hex digits"
        )));
    }
    Ok(())
}

fn wrapped(meta: &BTreeMap<String, String>, path: &str, epoch: u64) -> Result<(), Error> {
    let named = meta.get(EPOCH).and_then(|named| named.parse::<u64>().ok());
    if named != Some(epoch) {
        return Err(invalid(format!(
            "{path} names no {EPOCH} of {epoch}: a sealed file's key is wrapped under the epoch it is written at"
        )));
    }
    if meta.get(WRAP).is_none_or(String::is_empty) {
        return Err(invalid(format!("{path} carries no {WRAP}")));
    }
    Ok(())
}

pub(crate) fn sealed_commit(
    ctx: &ExecCtx,
    writer: Principal,
    folder: String,
    epoch: u64,
    base: Option<BlobId>,
    message: String,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let segments = change_path(&folder)?;
    let folder = join(&segments);
    let protection = at(ctx, &folder)?.ok_or_else(|| not_found("no sealed folder here"))?;
    for change in &changes {
        match change {
            Change::Put { path, meta, .. } => wrapped(meta, path, epoch)?,
            Change::Symlink { path, .. } => {
                return Err(invalid(format!(
                    "{path}: a sealed folder holds no symlinks, whose targets are names in clear"
                )));
            }
            Change::SetOwnership { .. } => return Err(crate::commit::retired()),
            Change::Mkdir { .. } | Change::Remove { .. } | Change::Move { .. } => {}
        }
        for path in change.paths() {
            inside(&segments, path)?;
        }
    }
    let read_by = match protection {
        Seal::Mls(sealed) => {
            mls_writer(ctx, &folder, &sealed, epoch)?;
            ReadBy::Only(readers(ctx, &sealed)?.into_iter().collect())
        }
        Seal::Personal(sealed) => {
            personal::writer(ctx, &folder, &sealed, epoch)?;
            ReadBy::PersonalFolder(folder.as_str())
        }
    };
    crate::commit::commit(ctx, writer, base, message, changes, read_by).map(drop)
}

fn mls_writer(ctx: &ExecCtx, folder: &str, sealed: &SealedFolder, epoch: u64) -> Result<(), Error> {
    let group = mls_groups::group_of(ctx, folder)?;
    if let Some(reason) = behind(ctx, folder, sealed, &group)? {
        return Err(wrong_state(reason));
    }
    if epoch != group.epoch {
        return Err(wrong_state(format!(
            "{folder} is at epoch {}, not {epoch}: write at the current epoch",
            group.epoch
        )));
    }
    mls_groups::member::<Asked>(ctx, folder, &group)?;
    Ok(())
}

pub(crate) fn plain(ctx: &QueryCtx, changes: &[Change]) -> Result<(), Error> {
    for path in changes.iter().flat_map(Change::paths) {
        let segments = change_path(path)?;
        let within = sealed_at_or_above(ctx, &segments)?.is_some();
        if within || sealed_beneath(ctx, &segments)? {
            return Err(wrong_state(format!(
                "{path} is a sealed folder, in one or above one: only SealedCommit writes below a sealed folder, and nothing writes over one"
            )));
        }
    }
    Ok(())
}

pub(crate) fn unguarded(ctx: &QueryCtx, path: &str) -> Result<(), Error> {
    let folder = join(&change_path(path)?);
    if at(ctx, &folder)?.is_some() {
        return Err(wrong_state(format!(
            "{folder} is sealed: its guard stays while it is"
        )));
    }
    Ok(())
}

pub(crate) fn personal_state(
    ctx: &QueryCtx,
    path: &str,
) -> Result<Option<crate::delivery::State>, Error> {
    match sealed_at_or_above(ctx, &change_path(path)?)? {
        Some((folder, Seal::Personal(key))) => personal::state(ctx, folder, key).map(Some),
        Some((_, Seal::Mls(_))) | None => Ok(None),
    }
}

pub(crate) fn sealed_to(
    ctx: &QueryCtx,
    paths: &[String],
) -> Result<Vec<Option<Open<SealedTo>>>, Error> {
    let to = |path: &String| {
        let sealed = at(ctx, &folder_of(path)?)?;
        Ok(sealed.map(|sealed| match sealed {
            Seal::Mls(_) => SealedTo::Group.into(),
            Seal::Personal(folder) => SealedTo::Account(folder.account).into(),
        }))
    };
    paths.iter().map(to).collect()
}

pub(crate) fn state(ctx: &QueryCtx, path: &str) -> Result<Option<SealedState>, Error> {
    let segments = change_path(path)?;
    let Some((folder, sealed)) = sealed_at_or_above(ctx, &segments)? else {
        return Ok(None);
    };
    let Seal::Mls(sealed) = sealed else {
        return Err(wrong_state(
            "use PersonalFolder for an account's sealed folder",
        ));
    };
    let group = mls_groups::group_of(ctx, &folder)?;
    let behind = behind(ctx, &folder, &sealed, &group)?;
    Ok(Some(SealedState {
        folder,
        sealed,
        group,
        behind,
    }))
}

pub(crate) fn readers_of(
    ctx: &QueryCtx,
    path: &str,
    after: Option<u64>,
    limit: u32,
) -> Result<Vec<u64>, Error> {
    let segments = change_path(path)?;
    let Some((_, sealed)) = sealed_at_or_above(ctx, &segments)? else {
        return Err(not_found(format!("no folder at or above {path} is sealed")));
    };
    let readers = match sealed {
        Seal::Personal(row) => BTreeSet::from([row.account]),
        Seal::Mls(group) => readers(ctx, &group)?,
    };
    let past = |account: &u64| after.is_none_or(|after| *account > after);
    let page = readers.into_iter().filter(past).take(limit.max(1) as usize);
    Ok(page.collect())
}

pub(crate) fn folder_of(path: &str) -> Result<String, Error> {
    Ok(join(&change_path(path)?))
}

pub(crate) fn chain(
    ctx: &QueryCtx,
    path: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let folder = folder_of(path)?;
    let mut range = CHAIN.prefix_of(&folder);
    range.start = CHAIN.key(&(folder, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(CHAIN
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), bytes)| (epoch, bytes))
        .collect())
}
