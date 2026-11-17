//! Every change each room was mirrored, kept as one opens there and never forgotten, and filled in
//! for those opened before from the commits told (`IndexRooms`, a page a block): `RoomChanges` reads
//! them.
use ::program::abi::role::SCHEDULER;
use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted, abi, invalid};
use scheduler_contract as scheduler;
use store::{PageRequest, PageResponse};

use crate::state::{COMMITS, INDEX_DONE, INDEXED, ROOM_CHANGES};
use crate::{Mirror, Op};

pub(crate) fn kept(ctx: &ExecCtx, room: &str, repo: &str, n: u64) {
    ROOM_CHANGES.insert(ctx, &(room.to_owned(), repo.to_owned(), n));
}

pub(crate) fn room_changes(
    ctx: &QueryCtx,
    rooms: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<Mirror>, Error> {
    let mut prefixes: Vec<Vec<u8>> = rooms.iter().map(|room| ROOM_CHANGES.key(room)).collect();
    prefixes.sort();
    prefixes.dedup();
    let listing = page.listing(ctx, PageRequest::scope_of(&prefixes))?;
    let mut found = Vec::new();
    for prefix in &prefixes {
        let enough = found.len() as u64 > listing.limit();
        if enough {
            break;
        }
        for key in ROOM_CHANGES.scan(ctx, listing.scan_ahead(prefix))? {
            found.push((ROOM_CHANGES.key(&key), key));
        }
    }
    Ok(listing
        .reply(found)
        .map(|(room, repo, n)| Mirror { repo, n, room }))
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "indexing the changes each room was mirrored needs a nonzero page limit",
        ));
    }
    if INDEX_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(());
    }
    let page = PageRequest {
        after: INDEXED.get(ctx)?,
        limit: Some(limit),
    };
    let batch = COMMITS.range(ctx, &page)?;
    for ((repo, _), (n, room)) in batch.items {
        kept(ctx, &room, &repo, n);
    }
    let Some(next) = batch.next else {
        INDEX_DONE.put(ctx, &true);
        return Ok(());
    };
    INDEXED.put(ctx, &next);
    let env = ctx.env();
    let again = scheduler::Op::Schedule {
        height: env.height + 1,
        target: env.program.clone(),
        payload: abi::encode(&Op::IndexRooms { limit }),
    };
    ctx.emit(env.role(SCHEDULER)?.clone(), &again, Wanted::None);
    Ok(())
}
