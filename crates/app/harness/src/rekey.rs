//! RekeyPlaces: rows kept under a chat channel or thread written as its room's resource address move,
//! a bounded page a call, to the one key `Place::key` gives that place.
use ::program::{Error, ExecCtx, Range};
use identity_contract::AccountNumber;
use store::Map;

use crate::covers::{COVERED, COVERS};
use crate::state::{ALSO, BOUND, PLACES, THREADS, VACATED};
use crate::{Place, PlacesFrom};

fn one_key(key: &str) -> Option<String> {
    let place = Place::of_key(key)?;
    let in_chat = matches!(place, Place::Channel { .. } | Place::Thread { .. });
    let one = place.key();
    (in_chat && one != key).then_some(one)
}

fn range(prefix: &'static str, after: Option<Vec<u8>>, size: u64) -> Range {
    let range = Range::prefix(prefix);
    let range = match after {
        Some(after) => range.after(after),
        None => range,
    };
    range.limit(size)
}

pub(crate) fn rekey(ctx: &ExecCtx, from: Option<PlacesFrom>, limit: u64) -> Result<(), Error> {
    let size = limit.max(1);
    let next = match from.unwrap_or(PlacesFrom::Bound(None)) {
        PlacesFrom::Bound(after) => Some(match bound(ctx, after, size)? {
            Some(last) => PlacesFrom::Bound(Some(last)),
            None => PlacesFrom::Vacated(None),
        }),
        PlacesFrom::Vacated(after) => Some(match moved(ctx, &VACATED, after, size)? {
            Some(last) => PlacesFrom::Vacated(Some(last)),
            None => PlacesFrom::Covers(None),
        }),
        PlacesFrom::Covers(after) => Some(match covers(ctx, after, size)? {
            Some(last) => PlacesFrom::Covers(Some(last)),
            None => PlacesFrom::Places(None),
        }),
        PlacesFrom::Places(after) => {
            moved(ctx, &PLACES, after, size)?.map(|last| PlacesFrom::Places(Some(last)))
        }
    };
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

fn bound(
    ctx: &ExecCtx,
    after: Option<(AccountNumber, String)>,
    size: u64,
) -> Result<Option<(AccountNumber, String)>, Error> {
    let after = after.map(|key| BOUND.key(&key));
    let rows = BOUND.scan(ctx, range(BOUND.prefix(), after, size))?;
    let read_whole = (rows.len() as u64) < size;
    let last = rows.last().map(|(key, _)| key.clone());
    for ((agent, key), binding) in rows {
        let Some(one) = one_key(&key) else {
            continue;
        };
        BOUND.remove(ctx, &(agent, key.clone()));
        let moved = BOUND.get(ctx, &(agent, one.clone()))?.is_none();
        if moved {
            BOUND.put(ctx, &(agent, one.clone()), &binding);
        }
        if let Some(place) = ALSO.get(ctx, &(binding.thread, key.clone()))? {
            ALSO.remove(ctx, &(binding.thread, key.clone()));
            if moved {
                ALSO.put(ctx, &(binding.thread, one.clone()), &place);
            }
        }
        if let Some(mut row) = THREADS.get(ctx, &binding.thread)?
            && row.place == key
        {
            row.place = one;
            THREADS.put(ctx, &binding.thread, &row);
        }
    }
    Ok(last.filter(|_| !read_whole))
}

fn moved(
    ctx: &ExecCtx,
    map: &Map<(AccountNumber, String), u64>,
    after: Option<(AccountNumber, String)>,
    size: u64,
) -> Result<Option<(AccountNumber, String)>, Error> {
    let after = after.map(|key| map.key(&key));
    let rows = map.scan(ctx, range(map.prefix(), after, size))?;
    let read_whole = (rows.len() as u64) < size;
    let last = rows.last().map(|(key, _)| key.clone());
    for ((agent, key), thread) in rows {
        let Some(one) = one_key(&key) else {
            continue;
        };
        map.remove(ctx, &(agent, key));
        if map.get(ctx, &(agent, one.clone()))?.is_none() {
            map.put(ctx, &(agent, one), &thread);
        }
    }
    Ok(last.filter(|_| !read_whole))
}

fn covers(
    ctx: &ExecCtx,
    after: Option<(String, String)>,
    size: u64,
) -> Result<Option<(String, String)>, Error> {
    let after = after.map(|key| COVERS.key(&key));
    let rows = COVERS.scan(ctx, range(COVERS.prefix(), after, size))?;
    let read_whole = (rows.len() as u64) < size;
    let last = rows.last().map(|(key, _)| key.clone());
    for ((by, at), place) in rows {
        let Some(one) = one_key(&at) else {
            continue;
        };
        COVERS.remove(ctx, &(by.clone(), at.clone()));
        COVERED.remove(ctx, &(at, by.clone()));
        COVERS.put(ctx, &(by.clone(), one.clone()), &place);
        COVERED.insert(ctx, &(one, by));
    }
    Ok(last.filter(|_| !read_whole))
}
