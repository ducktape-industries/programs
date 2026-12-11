//! Everything conversations keeps, declared once: each table's key and value types, and the one
//! place a message row is stored and read back. Every key leads with a resource's root key, so
//! "in this conversation" is one prefix scan.

use ::program::Range;
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use mls_groups::{
    ACCOUNT_KEYS, ACCOUNT_UPLOADS, COMMITS, GROUPS, KEY_PACKAGES, SWEPT, WELCOMES,
};
use store::{Item, Kind, Map, Owned, Set};

use crate::{AccountNumber, Block, Emoji, MsgRow, Notices, Principal, Reaction, plain_text, tags};

type RootKey = String;
type Seq = u64;

pub const ACCESS: Map<RootKey, crate::Access> = Map::new("access/");
pub const HOOKS: Map<String, crate::Hooks> = Map::new("hooks/");
pub const HEARING: Map<String, crate::Tags> = Map::new("hearing/");
pub const HEARING_TOP_LEVEL: Map<String, crate::hearing::TopLevel> = Map::new("hearing-top-level/");
pub const PART_LABELS: Map<String, crate::Tags> = Map::new("part-label/");
pub const PLACES_OF: Map<String, crate::Tags> = Map::new("place-of/");
pub const HANDING: Set<String> = Set::new("handing/");
pub const SWITCHES: Map<(String, crate::Switch), bool> = Map::new("switches/");
pub const FOLLOWING: Set<(RootKey, AccountNumber)> = Set::new("following/");
pub const FOLLOWED: Set<(AccountNumber, RootKey)> = Set::new("followed/");
pub const HEADS: Map<RootKey, Seq> = Map::new("head/");
pub const MESSAGES: Map<(RootKey, Seq), Stored> = Map::new("stored/");
pub const MESSAGE_IDS: Map<String, Owned<(RootKey, Seq), Authored>> = Map::new("message-id/");
pub const CLIENTS: Map<(RootKey, Seq), String> = Map::new("client/");
pub const REACTIONS: Set<(RootKey, Seq, String, Principal)> = Set::new("reaction/");

pub const ROOTS: Set<(RootKey, Seq)> = Set::new("root/");
pub const REPLIES: Set<(RootKey, Seq, Seq)> = Set::new("reply/");
pub const ANSWERED: Map<(RootKey, Principal, Seq), Seq> = Map::new("answered/");
pub const PARTICIPANTS: Map<(RootKey, Seq, Principal), Seq> = Map::new("participant/");
pub const LISTENERS: Map<(RootKey, AccountNumber), u64> = Map::new("listener/");
pub const LISTENING: Set<(AccountNumber, RootKey)> = Set::new("listening/");
pub const POSTED: Map<(RootKey, Principal), Seq> = Map::new("posted/");
pub const POSTED_IN: Set<(AccountNumber, RootKey)> = Set::new("posted-in/");
pub const LAST_RESPONDERS: Map<(RootKey, Option<Seq>), (AccountNumber, Seq)> =
    Map::new("last-responder/");
pub const TURNS: Map<(RootKey, Seq), Vec<AccountNumber>> = Map::new("turn/");
pub const OWED_NEXT: Item<u64> = Item::new("owed-next");
pub const OWED: Map<(AccountNumber, u64), crate::owed::Owed> = Map::new("owed/");
pub const OWED_AT: Map<(RootKey, RootKey, Seq, AccountNumber), u64> = Map::new("owed-at/");
pub const TAKING_PART: Map<(RootKey, Option<Seq>, Principal), Seq> = Map::new("taking-part/");

pub const MENTIONED: Map<(RootKey, Seq, Principal), Seq> = Map::new("mentioned/");
pub const NOTICES: Map<(AccountNumber, RootKey), Notices> = Map::new("notices/");
pub const WATCHERS: Map<(RootKey, AccountNumber), u64> = Map::new("watcher/");
pub const WATCHING: Set<(AccountNumber, RootKey)> = Set::new("watching/");
pub const LEASES: Map<(RootKey, Option<Seq>), Lease> = Map::new("lease/");
pub const ANSWERING: Map<(RootKey, Option<Seq>, AccountNumber), u64> = Map::new("answering/");
pub const PLACE_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("place-watcher/");
pub const POST_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("post-watcher/");
pub const NAMES: Map<ProgramId, crate::names::Name> = Map::new("program-name/");
pub const WORDS: Set<(String, u64, Seq, RootKey)> = Set::new("word/");
pub const ROOM_WORDS: Set<(RootKey, String, u64, Seq)> = Set::new("room-word/");
pub const ROOM_EPOCHS: Map<RootKey, u64> = Map::new("room-epoch/");
pub const WRAPS: Map<(RootKey, [u8; 32], u64), Wrapping> = Map::new("wrap/");
pub const SEALED_BODIES: Map<(RootKey, Seq), Body> = Map::new("sealed-body/");
pub const SEALED_READERS: Set<(AccountNumber, RootKey)> = Set::new("sealed-reader/");
pub const MLS_BODIES: Map<(RootKey, Seq), Vec<u8>> = Map::new("mls-body/");
pub type ArchiveEntry = (u64, u64, Vec<u8>);
pub const ACCOUNT_GENERATIONS: store::Set<(RootKey, u64, Vec<u8>)> =
    store::Set::new("account-generation/");
pub const ARCHIVE: Map<(RootKey, AccountNumber, u64), ArchiveEntry> = Map::new("archive/");
pub const DEVICE_GENERATIONS: Map<String, u64> = Map::new("device-generation/");
pub const ARCHIVE_CHAINS: Map<(String, u64), Vec<u8>> = Map::new("archive-chain/");
pub const EMOJIS: Map<String, Owned<Emoji>> = Map::new("emoji/");
pub const ATTACHED: Map<(String, [u8; 32], RootKey, Seq), BlobId> = Map::new("attached/");
pub const SAVED: Set<(AccountNumber, u64, RootKey, Seq)> = Set::new("saved/");
pub const SAVED_AT: Map<(AccountNumber, RootKey, Seq), u64> = Map::new("saved-at/");
pub const PART_HEADS: Map<(RootKey, String), (u64, Seq)> = Map::new("part-head/");
pub const SEQ_PLACES: Map<(RootKey, Seq), String> = Map::new("seq-place/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    ACCESS.table(),
    HOOKS.table(),
    HEARING.table(),
    PART_LABELS.table(),
    PLACES_OF.table(),
    HANDING.table(),
    FOLLOWING.table(),
    FOLLOWED.table(),
    HEADS.table(),
    MESSAGES.table(),
    MESSAGE_IDS.table(),
    CLIENTS.table(),
    ANSWERED.table(),
    PARTICIPANTS.table(),
    LISTENERS.table(),
    POSTED.table(),
    LAST_RESPONDERS.table(),
    TURNS.table(),
    OWED_NEXT.table(),
    OWED.table(),
    OWED_AT.table(),
    TAKING_PART.table(),
    MENTIONED.table(),
    NOTICES.table(),
    WATCHERS.table(),
    LEASES.table(),
    ANSWERING.table(),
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
    ACCOUNT_GENERATIONS.table(),
    SWEPT.table(),
    EMOJIS.table(),
    ATTACHED.table(),
    SAVED_AT.table(),
    PART_HEADS.table(),
    SEQ_PLACES.table(),
    SWITCHES.table(),
    HEARING_TOP_LEVEL.table(),
];

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stored {
    pub(crate) root_key: RootKey,
    pub(crate) seq: Seq,
    message_id: String,
    pub(crate) author: Principal,
    height: u64,
    pub(crate) time: u64,
    pub(crate) blocks: Vec<Block>,
    deleted: bool,
    edited: bool,
    rev: u32,
    edited_at: Option<u64>,
    base_rev: Option<u32>,
    thread: Option<Seq>,
    reply_count: u64,
    last_reply_seq: Option<Seq>,
    reactions: Vec<(String, u64)>,
}

impl Stored {
    pub(crate) fn row(self) -> MsgRow {
        MsgRow {
            text: plain_text(&self.blocks),
            tags: tags(&self.blocks),
            reactions: (self.reactions.into_iter())
                .map(|(emoji, count)| Reaction {
                    emoji,
                    count,
                    reacted_by_me: false,
                })
                .collect(),
            root_key: self.root_key,
            seq: self.seq,
            message_id: self.message_id,
            author: self.author,
            height: self.height,
            time: self.time,
            blocks: self.blocks,
            deleted: self.deleted,
            edited: self.edited,
            rev: self.rev,
            edited_at: self.edited_at,
            base_rev: self.base_rev,
            thread: self.thread,
            reply_count: self.reply_count,
            last_reply_seq: self.last_reply_seq,
        }
    }
}

pub(crate) fn newest_first(n: u64) -> u64 {
    u64::MAX - n
}

pub(crate) fn note_part(ctx: &ExecCtx, root_key: &str, seq: Seq, shown: bool) -> Result<(), Error> {
    let Some((resource, anchor)) = crate::address::part_key(root_key) else {
        return Ok(());
    };
    let key = (resource.to_owned(), anchor.to_owned());
    let (count, head) = PART_HEADS.get(ctx, &key)?.unwrap_or((0, 0));
    PART_HEADS.put(ctx, &key, &(count + u64::from(shown), head.max(seq)));
    Ok(())
}

pub(crate) fn seq_key(root_key: &str) -> RootKey {
    crate::address::resource_key(root_key).to_owned()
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
    crate::index::rewrite(ctx, before, row)?;
    MESSAGES.put(ctx, &key, &Stored::from(row.clone()));
    if let Some((resource, anchor)) = crate::address::part_key(&row.root_key) {
        SEQ_PLACES.put(ctx, &(resource.to_owned(), row.seq), &anchor.to_owned());
    }
    Ok(())
}

impl From<MsgRow> for Stored {
    fn from(row: MsgRow) -> Stored {
        let MsgRow {
            root_key,
            seq,
            message_id,
            author,
            height,
            time,
            blocks,
            text: _,
            deleted,
            edited,
            rev,
            edited_at,
            base_rev,
            thread,
            reply_count,
            last_reply_seq,
            reactions,
            tags: _,
        } = row;
        Stored {
            root_key,
            seq,
            message_id,
            author,
            height,
            time,
            blocks,
            deleted,
            edited,
            rev,
            edited_at,
            base_rev,
            thread,
            reply_count,
            last_reply_seq,
            reactions: (reactions.into_iter())
                .map(|reaction| (reaction.emoji, reaction.count))
                .collect(),
        }
    }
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
    let before = Range::new(all.start.clone(), Some(at.clone()))
        .reverse()
        .limit(half);
    let from = Range::new(at, all.end).limit(limit - half);
    let mut rows: Vec<Stored> = (MESSAGES.scan(ctx, before)?.into_iter().rev())
        .map(|(_, row)| row)
        .collect();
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

pub struct Authored;

impl Kind for Authored {
    const KIND: &'static str = "chat.message";
}

impl Kind for Emoji {
    const KIND: &'static str = "chat.emoji";
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lease {
    pub(crate) holder: Principal,
    pub(crate) height: u64,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wrapping {
    pub(crate) wrapped: Vec<u8>,
    pub(crate) unopenable: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Body {
    pub(crate) epoch: u64,
    pub(crate) nonce: [u8; 24],
    pub(crate) ct: Vec<u8>,
}
