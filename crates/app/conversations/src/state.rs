//! Everything conversations keeps, declared once: each table's key and value types, and the one
//! place a message row is stored and read back. Every key leads with a resource's root key, so
//! "in this conversation" is one prefix scan.
use ::program::Range;
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, not_found};
pub(crate) use conversations_contract::{
    ACCESS, ANSWERED, ARCHIVE, ARCHIVE_CHAINS, ATTACHED, Body, CLIENTS, DEVICE_GENERATIONS, EMOJIS,
    FOLLOWED, FOLLOWING, HEADS, HEARING, HOOKS, INVOLVED_BY_TIP, LEASES, LISTENERS, LISTENING,
    Lease, MEMBERSHIP, MESSAGE_IDS, MESSAGES, MLS_BODIES, NAMES, NAMING, NOTICES, PART_HEADS,
    PART_LABELS, PLACE_WATCHERS, PLACES_OF, POSTED, POSTED_IN, REACTIONS, REPLIES, ROOM_EPOCHS,
    ROOM_WORDS, ROOTS, RootKey, SAVED, SAVED_AT, SEALED_BODIES, SEQ_PLACES, SWITCHES, Seq, Stored,
    TAKING_PART, WATCHING, WORDS, WRAPS, Wrapping, newest_first, seq_key,
};

pub use mls_groups::{
    ACCOUNT_POOLS, COMMITS, DEPARTURES, GROUPS, KEY_PACKAGES, POOL_UPLOADS, WELCOMES,
};

pub(crate) use crate::legacy::{ACCOUNT_KEYS, ACCOUNT_UPLOADS, SWEPT};

pub(crate) use crate::seats::{DOORS, INDEXING, SEATS};

use store::{Map, Set};

use crate::{AccountNumber, MsgRow};

pub const HANDING: Set<String> = Set::new("handing/");
pub const INVOLVED: Map<(AccountNumber, RootKey, Option<Seq>), Seq> = Map::new("involved/");
pub const WATCHERS: Map<(RootKey, AccountNumber), u64> = Map::new("watcher/");
pub const POST_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("post-watcher/");
pub const SEALED_READERS: Set<(AccountNumber, RootKey)> = Set::new("sealed-reader/");
pub const ACCOUNT_GENERATIONS: store::Set<(RootKey, u64, Vec<u8>)> =
    store::Set::new("account-generation/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    ACCESS.table(),
    HOOKS.table(),
    HEARING.table(),
    MEMBERSHIP.table(),
    NAMING.table(),
    PART_LABELS.table(),
    PLACES_OF.table(),
    HANDING.table(),
    crate::thread_links::THREAD_LINKS.table(),
    FOLLOWING.table(),
    FOLLOWED.table(),
    HEADS.table(),
    MESSAGES.table(),
    MESSAGE_IDS.table(),
    CLIENTS.table(),
    ANSWERED.table(),
    LISTENERS.table(),
    POSTED.table(),
    crate::retired::LAST_RESPONDERS.table(),
    crate::retired::TURNS.table(),
    crate::retired::OWED_NEXT.table(),
    crate::retired::OWED.table(),
    crate::retired::OWED_AT.table(),
    TAKING_PART.table(),
    INVOLVED.table(),
    INVOLVED_BY_TIP.table(),
    NOTICES.table(),
    WATCHERS.table(),
    LEASES.table(),
    crate::retired::ANSWERING.table(),
    PLACE_WATCHERS.table(),
    POST_WATCHERS.table(),
    NAMES.table(),
    ROOM_EPOCHS.table(),
    WRAPS.table(),
    SEALED_BODIES.table(),
    GROUPS.table(),
    KEY_PACKAGES.table(),
    COMMITS.table(),
    WELCOMES.table(),
    MLS_BODIES.table(),
    ARCHIVE.table(),
    ARCHIVE_CHAINS.table(),
    DEVICE_GENERATIONS.table(),
    ACCOUNT_KEYS.table(),
    ACCOUNT_UPLOADS.table(),
    ACCOUNT_POOLS.table(),
    POOL_UPLOADS.table(),
    ACCOUNT_GENERATIONS.table(),
    SWEPT.table(),
    EMOJIS.table(),
    ATTACHED.table(),
    SAVED_AT.table(),
    PART_HEADS.table(),
    SEQ_PLACES.table(),
    SWITCHES.table(),
    DEPARTURES.table(),
    DOORS.table(),
    SEATS.table(),
    INDEXING.table(),
    crate::thread_links::INDEXING.table(),
];

pub(crate) fn note_part(ctx: &ExecCtx, root_key: &str, seq: Seq, shown: bool) -> Result<(), Error> {
    let Some((resource, anchor)) = crate::address::part_key(root_key) else {
        return Ok(());
    };
    let key = (resource.to_owned(), anchor.to_owned());
    let (count, head) = PART_HEADS.get(ctx, &key)?.unwrap_or((0, 0));
    PART_HEADS.put(ctx, &key, &(count + u64::from(shown), head.max(seq)));
    Ok(())
}

pub(crate) fn message(ctx: &QueryCtx, root_key: &str, seq: Seq) -> Result<MsgRow, Error> {
    stored(ctx, &(root_key.to_owned(), seq))?
        .map(Stored::row)
        .ok_or_else(|| not_found(format!("no message {root_key}/{seq}")))
}

pub(crate) fn rooted(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<Seq>,
) -> Result<Option<Seq>, Error> {
    let Some(seq) = thread else {
        return Ok(None);
    };
    Ok(Some(message(ctx, root_key, seq)?.thread.unwrap_or(seq)))
}

pub(crate) fn messages(
    ctx: &QueryCtx,
    at: impl IntoIterator<Item = (RootKey, Seq)>,
) -> Result<Vec<MsgRow>, Error> {
    at.into_iter()
        .filter_map(|key| stored(ctx, &key).transpose())
        .map(|row| row.map(Stored::row))
        .collect()
}

pub(crate) fn place_of(ctx: &QueryCtx, root_key: &str, seq: Seq) -> Result<RootKey, Error> {
    let resource = seq_key(root_key);
    Ok(match SEQ_PLACES.get(ctx, &(resource.clone(), seq))? {
        Some(anchor) => crate::address::part_root_key(&resource, &anchor),
        None => resource,
    })
}

pub(crate) fn put_message(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let key = (row.root_key.clone(), row.seq);
    let before = MESSAGES.get(ctx, &key)?.map(|kept| kept.blocks);
    crate::attached::rewrite(ctx, before.as_deref(), row)?;
    crate::thread_links::rewrite(ctx, before.as_deref(), row);
    crate::index::rewrite(ctx, before, row)?;
    MESSAGES.put(ctx, &key, &Stored::from(row.clone()));
    if let Some((resource, anchor)) = crate::address::part_key(&row.root_key) {
        SEQ_PLACES.put(ctx, &(resource.to_owned(), row.seq), &anchor.to_owned());
    }
    Ok(())
}

pub(crate) fn stored(ctx: &QueryCtx, key: &(RootKey, Seq)) -> Result<Option<Stored>, Error> {
    MESSAGES.get(ctx, &(place_of(ctx, &key.0, key.1)?, key.1))
}

pub(crate) fn stored_between(
    ctx: &QueryCtx,
    root_key: &str,
    lo: Seq,
    hi: Seq,
) -> Result<Vec<Stored>, Error> {
    let resource = seq_key(root_key);
    let at = |seq: Seq| MESSAGES.key(&(resource.clone(), seq));
    let own = MESSAGES.scan(ctx, Range::new(at(lo), Some(at(hi))))?;
    let mut rows: Vec<Stored> = own.into_iter().map(|(_, row)| row).collect();
    let placed = |seq: Seq| SEQ_PLACES.key(&(resource.clone(), seq));
    for ((_, seq), anchor) in SEQ_PLACES.scan(ctx, Range::new(placed(lo), Some(placed(hi))))? {
        let place = crate::address::part_root_key(&resource, &anchor);
        rows.extend(MESSAGES.get(ctx, &(place, seq))?);
    }
    rows.sort_by_key(|row| row.seq);
    Ok(rows)
}

pub(crate) fn around_place(
    ctx: &QueryCtx,
    place: &str,
    seq: Seq,
    limit: u64,
) -> Result<Vec<Stored>, Error> {
    let half = limit / 2;
    let all = MESSAGES.prefix_of(&place.to_owned());
    let at = MESSAGES.key(&(place.to_owned(), seq));
    let mut rows = Vec::new();
    if half > 0 {
        let before = Range::new(all.start, Some(at.clone()));
        let earlier = MESSAGES.scan(ctx, before.reverse().limit(half))?;
        rows.extend(earlier.into_iter().rev().map(|(_, row)| row));
    }
    let from = Range::new(at, all.end).limit(limit - half);
    rows.extend(MESSAGES.scan(ctx, from)?.into_iter().map(|(_, row)| row));
    Ok(rows)
}

pub(crate) fn toggle<K: store::KeyCodec>(ctx: &ExecCtx, set: &Set<K>, key: &K, on: bool) {
    if on {
        set.insert(ctx, key);
    } else {
        set.remove(ctx, key);
    }
}
