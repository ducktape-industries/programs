//! The most bytes a network lets one new file hold in git, which the vote or the holder of forge's
//! name sets: every blob forge would store is asked here, and named by its path in its commit.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, capacity};
use gitcore::{Commit, Hash, Kind, Object, Oid, Tree};

use crate::ops::refusal_of;
use crate::state::{FILE_LIMIT, OBJECTS, place_of};

pub(crate) fn set(ctx: &ExecCtx, bytes: Option<u64>) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(
        ctx,
        "limits the size of a new file in git",
    )?;
    match bytes {
        Some(bytes) => FILE_LIMIT.put(ctx, &bytes),
        None => FILE_LIMIT.remove(ctx),
    }
    Ok(())
}

pub(crate) fn admit(
    ctx: &QueryCtx,
    hash: Hash,
    brought: &BTreeMap<Oid, Object>,
) -> Result<(), Error> {
    let Some(most) = FILE_LIMIT.get(ctx)? else {
        return Ok(());
    };
    let files = brought
        .iter()
        .filter(|(_, object)| object.kind == Kind::Blob)
        .map(|(id, object)| (id, object.body.len() as u64));
    for (id, size) in files.filter(|(_, size)| *size > most) {
        if stored(ctx, id)? {
            continue;
        }
        let file = match path_of(hash, brought, id).map_err(refusal_of)? {
            Some(path) => format!("{path} is {size} bytes"),
            None => format!(
                "git blob {id} is {size} bytes (no commit beside it names its path: `git rev-list --objects --all | grep {id}` prints it)"
            ),
        };
        return Err(capacity(format!(
            "{file}, and a new file in git holds at most {most} bytes on this network (forge's FileLimit): nothing was written"
        )));
    }
    Ok(())
}

fn stored(ctx: &QueryCtx, id: &Oid) -> Result<bool, Error> {
    let loose = OBJECTS.has(ctx, &id.as_bytes().to_vec());
    Ok(loose || place_of(ctx, id)?.is_some())
}

fn path_of(
    hash: Hash,
    brought: &BTreeMap<Oid, Object>,
    blob: &Oid,
) -> gitcore::Result<Option<String>> {
    let mut folders: Vec<(Oid, Vec<u8>)> = Vec::new();
    for commit in brought
        .values()
        .filter(|object| object.kind == Kind::Commit)
    {
        folders.push((Commit::parse(&commit.body, hash)?.tree, Vec::new()));
    }
    let mut walked = BTreeSet::new();
    while let Some((folder, above)) = folders.pop() {
        let fresh = walked.insert(folder);
        let Some(tree) = brought.get(&folder).filter(|_| fresh) else {
            continue;
        };
        for entry in Tree::parse(&tree.body, hash)?.entries {
            let mut path = above.clone();
            path.extend_from_slice(&entry.name);
            if entry.id == *blob {
                return Ok(Some(String::from_utf8_lossy(&path).into_owned()));
            }
            if entry.mode.is_directory() {
                path.push(b'/');
                folders.push((entry.id, path));
            }
        }
    }
    Ok(None)
}
