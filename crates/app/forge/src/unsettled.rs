//! Which objects a collection still has to walk: each one from the block that stores it until forge's
//! node finds it under a commit that stays, the head of a repository or what a merged change landed
//! as. Whatever a settled object names is settled or stays, so a walk stops at each.
use ::program::{Error, ExecCtx, QueryCtx, Range, wrong_state};
use gitcore::{Kind, Oid};

use crate::collect::{is_open, linked, oid_from};
use crate::objects::{ObjectStore, blob_id_of, oid_of, stored};
use crate::state::{
    HeldLink, LINKS, OBJECTS, PLACES, SORTED, STAYING, Sorted, UNSETTLED, place_of,
};

pub(crate) fn stamped(ctx: &ExecCtx, key: &Vec<u8>) {
    UNSETTLED.put(ctx, key, &ctx.env().height);
}

pub(crate) fn named<'o>(
    ctx: &ExecCtx,
    oids: impl IntoIterator<Item = &'o Oid>,
) -> Result<(), Error> {
    let is_collecting = is_open(ctx)?;
    for oid in oids {
        let key = oid.as_bytes().to_vec();
        if !OBJECTS.has(ctx, &key) {
            listed_late(ctx, oid)?;
            continue;
        }
        let is_walked_now = is_collecting && UNSETTLED.has(ctx, &key);
        if is_walked_now {
            stamped(ctx, &key);
        }
    }
    Ok(())
}

pub(crate) fn stays(ctx: &ExecCtx, roots: &[Oid]) -> Result<(), Error> {
    let is_in_doubt = !SORTED.get(ctx)?.is_some_and(|sorted| sorted.is_whole());
    for root in roots {
        let root = root.as_bytes().to_vec();
        let may_be_unsettled = is_in_doubt || UNSETTLED.has(ctx, &root);
        if may_be_unsettled {
            STAYING.insert(ctx, &root);
        }
    }
    Ok(())
}

pub(crate) fn doubted(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some(sorted) = SORTED.get(ctx)? {
        let doubted = ctx.env().height;
        SORTED.put(ctx, &Sorted { doubted, ..sorted });
    }
    Ok(())
}

pub(crate) fn begun(ctx: &ExecCtx) {
    let doubted = ctx.env().height;
    let is_empty = |prefix: &str| ctx.scan(Range::prefix(prefix).limit(1)).is_empty();
    let holds_nothing = is_empty(OBJECTS.prefix()) && is_empty(PLACES.prefix());
    let walked = holds_nothing.then_some(doubted);
    SORTED.put(ctx, &Sorted { doubted, walked });
}

fn sorted(ctx: &QueryCtx) -> Result<Sorted, Error> {
    SORTED
        .get(ctx)?
        .ok_or_else(|| wrong_state("forge is still bringing over what earlier builds kept"))
}

pub(crate) fn covered(ctx: &ExecCtx, opened: u64) -> Result<bool, Error> {
    let sorted = sorted(ctx)?;
    if sorted.is_whole() {
        return Ok(true);
    }
    if opened >= sorted.doubted {
        let walked = Some(opened);
        SORTED.put(ctx, &Sorted { walked, ..sorted });
    }
    Ok(false)
}

pub(crate) fn told_apart(ctx: &QueryCtx) -> Result<(), Error> {
    match sorted(ctx)?.is_whole() {
        true => Ok(()),
        false => Err(wrong_state(
            "what stays is not told from what may go yet: Settle and Unsettle all forge holds, and Close",
        )),
    }
}

pub(crate) fn may_go(ctx: &QueryCtx, key: &Vec<u8>, read: u64) -> Result<bool, Error> {
    match UNSETTLED.get(ctx, key)? {
        Some(named) if named > read => Err(wrong_state(format!(
            "object {} was named at {named}, after this page was read at {read}",
            abi::hex(key)
        ))),
        found => Ok(found.is_some()),
    }
}

pub(crate) fn settle(ctx: &ExecCtx, oids: &[Vec<u8>]) -> Result<(), Error> {
    sorted(ctx)?;
    for key in oids {
        let Some(oid) = oid_from(key) else {
            continue;
        };
        if !stored(ctx, &oid)? {
            continue;
        }
        for parent in parents_of(ctx, key)? {
            let parent_key = parent.as_bytes().to_vec();
            let is_settled = stored(ctx, &parent)? && !UNSETTLED.has(ctx, &parent_key);
            if !is_settled {
                STAYING.insert(ctx, &parent_key);
            }
        }
        UNSETTLED.remove(ctx, key);
        STAYING.remove(ctx, key);
    }
    Ok(())
}

fn parents_of(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Vec<Oid>, Error> {
    Ok(match LINKS.get(ctx, key)? {
        Some(HeldLink::Commit { parents, .. }) => parents.iter().map(oid_of).collect(),
        Some(HeldLink::Tag(_)) | None => Vec::new(),
    })
}

pub(crate) fn unsettle(ctx: &ExecCtx, oids: &[Vec<u8>]) -> Result<(), Error> {
    if sorted(ctx)?.is_whole() {
        return Err(wrong_state(
            "forge's objects are sorted already: what stays only comes to settle",
        ));
    }
    let mut took_back = false;
    for key in oids {
        let Some(oid) = oid_from(key) else {
            continue;
        };
        if !OBJECTS.has(ctx, key) {
            listed_late(ctx, &oid)?;
            continue;
        }
        if !UNSETTLED.has(ctx, key) {
            stamped(ctx, key);
            took_back = true;
        }
    }
    match took_back {
        true => doubted(ctx),
        false => Ok(()),
    }
}

fn listed_late(ctx: &ExecCtx, oid: &Oid) -> Result<(), Error> {
    let header = match place_of(ctx, oid)? {
        Some(_) => None,
        None => ctx.blob_stat(blob_id_of(oid)),
    };
    let is_an_object = header.is_some_and(|header| Kind::parse(header.kind.as_bytes()).is_ok());
    if !is_an_object {
        return Ok(());
    }
    let key = oid.as_bytes().to_vec();
    ctx.blob_hold_on(blob_id_of(oid), OBJECTS.key(&key))?;
    OBJECTS.insert(ctx, &key);
    linked(ctx, &ObjectStore::new(ctx), oid);
    stamped(ctx, &key);
    doubted(ctx)
}

#[cfg(test)]
mod tests;
