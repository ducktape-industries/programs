//! Everything chat keeps, declared once: each table's key and value types,
//! and the one place a message row is stored and read back. Keys are
//! typed (`store::KeyCodec`: integers big-endian, strings and principals
//! NUL-terminated, so names list by name), values borsh. A tuple key scans by its leading
//! elements, which is how every "in this channel" read works.
use std::collections::BTreeMap;

use ::program::Range;
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Kind, Map, Owned, Set};

use crate::{
    AccountNumber, Block, ChannelRow, Emoji, MemberRow, MsgRow, Notices, Peer, Principal, Reaction,
    plain_text, tags,
};

type ChannelId = String;
type Seq = u64;

// Each channel is its opener's, of the kind `chat.channel`. Every op that reshapes a channel
// writes its row, its meta and its seats included, so the channel's policy decides who may.
pub const CHANNELS: Map<ChannelId, Owned<ChannelRow>> = Map::new("channel/");
// a channel's meta, beside its row: the ops that write it rewrite the row too
pub const CHANNEL_META: Map<ChannelId, BTreeMap<String, String>> = Map::new("channel-meta/");
/// The newest message's seq, per channel.
pub const HEADS: Map<ChannelId, Seq> = Map::new("head/");
// each message as chat keeps it
pub const MESSAGES: Map<(ChannelId, Seq), Stored> = Map::new("stored/");
/// Where each message id lives: ids are unique across channels.
// Each id is its author's, of the kind `chat.message`: only a post writes it, and the author's
// own edit or delete writes it again, so the message's policy decides them. The message itself
// (`MESSAGES`) is shared, since replies and reactions by others rewrite its row; a moderator's
// delete writes the tombstone there and the channel's row, never the author's id.
pub const MESSAGE_IDS: Map<String, Owned<(ChannelId, Seq), Authored>> = Map::new("message-id/");
pub const MEMBERS: Map<(ChannelId, Principal), MemberRow> = Map::new("member/");
pub const SEAT_COUNTS: Map<ChannelId, u64> = Map::new("seat-count/");
pub const CLIENTS: Map<(ChannelId, Seq), String> = Map::new("client/");
/// Who chose which emoji: `(channel, seq, emoji, principal)`.
pub const REACTIONS: Set<(ChannelId, Seq, String, Principal)> = Set::new("reaction/");

/// Timeline roots, newest first: `(channel, newest_first(seq))`.
pub const ROOTS: Set<(ChannelId, Seq)> = Set::new("root/");
/// Thread replies in post order: `(channel, root, reply)`.
pub const REPLIES: Set<(ChannelId, Seq, Seq)> = Set::new("reply/");
/// Each author's answered threads, newest answer first:
/// `(channel, root author, newest_first(last reply))` → the root's seq.
pub const ANSWERED: Map<(ChannelId, Principal, Seq), Seq> = Map::new("answered/");
pub const PARTICIPANTS: Map<(ChannelId, Seq, Principal), Seq> = Map::new("participant/");
// who listens to each channel, and the height each began: `(channel, account)` → height
pub const LISTENERS: Map<(ChannelId, AccountNumber), u64> = Map::new("listener/");
// the channels each account listens to: `(account, channel)`
pub const LISTENING: Set<(AccountNumber, ChannelId)> = Set::new("listening/");
// each principal's first message in each channel's timeline: `(channel, principal)` → its seq
pub const POSTED: Map<(ChannelId, Principal), Seq> = Map::new("posted/");
// the channels each account wrote in the timeline of, beside `POSTED`: `(account, channel)`
pub const POSTED_IN: Set<(AccountNumber, ChannelId)> = Set::new("posted-in/");
pub const POSTED_IN_FILLED: Item<()> = Item::new("posted-in-filled");
pub const JOINED_EVERYONE: Item<JoinWalk> = Item::new("joined-everyone");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub enum JoinWalk {
    After(Vec<u8>),
    Done,
}

pub const UNJOINED: Item<Unjoin> = Item::new("unjoined-uninvolved");
pub const UNJOINED_REVOKED: Item<Unjoin> = Item::new("unjoined-revoked");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub struct Unjoin {
    pub since: u64,
    pub until: u64,
    pub after: Option<Vec<u8>>,
    pub done: bool,
}

// each principal's first mention in each thread's replies (its root says its own):
// `(channel, root, principal)` → the seq of the reply that mentioned it
pub const MENTIONED: Map<(ChannelId, Seq, Principal), Seq> = Map::new("mentioned/");
pub const OPEN_ASKS: Map<(AccountNumber, ChannelId, Seq, Seq), u64> = Map::new("open-ask/");
pub const ASK_THREADS: Map<(AccountNumber, ChannelId, Seq), u64> = Map::new("ask-thread/");
pub const WAITING_SINCE: Set<(AccountNumber, u64, ChannelId, Seq)> = Set::new("waiting-since/");
// what of each channel still tells an account that cut its notices: `(account, channel)`
pub const NOTICES: Map<(AccountNumber, ChannelId), Notices> = Map::new("notices/");
// who watches each channel for a wait, and the height each began: `(channel, account)` → height
pub const WATCHERS: Map<(ChannelId, AccountNumber), u64> = Map::new("watcher/");
// the channels each account watches: `(account, channel)`
pub const WATCHING: Set<(AccountNumber, ChannelId)> = Set::new("watching/");
// a draft's text, a row per piece, folded on read: a growing draft adds a row, never rewrites one
pub const LEASES: Map<(ChannelId, Option<Seq>), Lease> = Map::new("lease/");
pub const PLACE_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("place-watcher/");
pub const PEERS: Map<ChannelId, Peer> = Map::new("linked/");
// what became of each post sent to a linked channel's peer: `(channel, message_id)` → its delivery
pub const DELIVERIES: Map<(ChannelId, String), crate::PeerDelivery> = Map::new("delivery/");
pub const WORDS: Set<(String, u64, Seq, ChannelId)> = Set::new("word/");
pub const ROOM_WORDS: Set<(ChannelId, String, u64, Seq)> = Set::new("room-word/");
pub const INDEX_BUILT: Item<()> = Item::new("index-built");
pub const ROOM_EPOCHS: Map<ChannelId, u64> = Map::new("room-epoch/");
pub const WRAPS: Map<(ChannelId, [u8; 32], u64), Wrapping> = Map::new("wrap/");
pub const SEALED_BODIES: Map<(ChannelId, Seq), Body> = Map::new("sealed-body/");
pub const SEALED_READERS: Set<(AccountNumber, ChannelId)> = Set::new("sealed-reader/");
pub const GROUPS: Map<ChannelId, crate::Group> = Map::new("mls-group/");
pub const DEVICE_ROOMS: Set<(Vec<u8>, ChannelId)> = Set::new("mls-device-room/");
pub const KEY_PACKAGES: Map<[u8; 32], KeyPackageRow> = Map::new("mls-key-package/");
pub type DevicePackage = (Vec<u8>, [u8; 32], u8, [u8; 32]);
pub const DEVICE_KEY_PACKAGES: Set<DevicePackage> = Set::new("mls-device-key-package/");
pub const COMMITS: Map<(ChannelId, u64), Vec<u8>> = Map::new("mls-commit/");
pub const WELCOMES: Map<(ChannelId, u64), Vec<u8>> = Map::new("mls-welcome/");
pub const MLS_BODIES: Map<(ChannelId, Seq), Vec<u8>> = Map::new("mls-body/");
pub const SWEPT: Item<Swept> = Item::new("mls-swept");
pub const EMOJIS: Map<String, Owned<Emoji>> = Map::new("emoji/");
pub const ATTACHED: Map<(String, [u8; 32], ChannelId, Seq), BlobId> = Map::new("attached/");
pub const ROOM_NAMES: Item<Vec<String>> = Item::new("room-names");
pub const SAVED: Set<(AccountNumber, u64, ChannelId, Seq)> = Set::new("saved/");
pub const SAVED_AT: Map<(AccountNumber, ChannelId, Seq), u64> = Map::new("saved-at/");
pub const ANSWERS: Map<(AccountNumber, u64, ChannelId, Seq), Answered> = Map::new("answers/");

/// The asks one reply answered, and the root of the thread it answered them in.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answered {
    pub(crate) thread: Seq,
    pub(crate) asks: Vec<Seq>,
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CHANNELS.table(),
    CHANNEL_META.table(),
    HEADS.table(),
    MESSAGES.table(),
    MESSAGE_IDS.table(),
    MEMBERS.table(),
    SEAT_COUNTS.table(),
    CLIENTS.table(),
    ANSWERED.table(),
    PARTICIPANTS.table(),
    LISTENERS.table(),
    POSTED.table(),
    POSTED_IN_FILLED.table(),
    JOINED_EVERYONE.table(),
    UNJOINED.table(),
    UNJOINED_REVOKED.table(),
    MENTIONED.table(),
    OPEN_ASKS.table(),
    ASK_THREADS.table(),
    NOTICES.table(),
    WATCHERS.table(),
    LEASES.table(),
    PLACE_WATCHERS.table(),
    PEERS.table(),
    DELIVERIES.table(),
    INDEX_BUILT.table(),
    ROOM_EPOCHS.table(),
    WRAPS.table(),
    SEALED_BODIES.table(),
    GROUPS.table(),
    KEY_PACKAGES.table(),
    COMMITS.table(),
    WELCOMES.table(),
    MLS_BODIES.table(),
    SWEPT.table(),
    EMOJIS.table(),
    ATTACHED.table(),
    ROOM_NAMES.table(),
    SAVED_AT.table(),
    ANSWERS.table(),
];

// A message as chat keeps it: the [`MsgRow`] a read answers, less what a
// read derives (its flat text and `#tags`, from `blocks`; whether the
// reader chose a reaction). [`put_message`] and [`Stored::row`] are the one
// mapping between the two.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stored {
    pub(crate) channel_id: ChannelId,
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
            channel_id: self.channel_id,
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

pub(crate) fn channel(ctx: &QueryCtx, id: &str) -> Result<ChannelRow, Error> {
    CHANNELS
        .get(ctx, &id.to_owned())?
        .ok_or_else(|| not_found(format!("no channel {id}")))
}

pub(crate) fn message(ctx: &QueryCtx, channel_id: &str, seq: Seq) -> Result<MsgRow, Error> {
    stored(ctx, &(channel_id.to_owned(), seq))?
        .map(Stored::row)
        .ok_or_else(|| not_found(format!("no message {channel_id}/{seq}")))
}

pub(crate) fn rooted(
    ctx: &QueryCtx,
    channel_id: &str,
    thread: Option<Seq>,
) -> Result<Option<Seq>, Error> {
    let Some(seq) = thread else {
        return Ok(None);
    };
    Ok(Some(message(ctx, channel_id, seq)?.thread.unwrap_or(seq)))
}

pub(crate) fn messages(
    ctx: &QueryCtx,
    at: impl IntoIterator<Item = (ChannelId, Seq)>,
) -> Result<Vec<MsgRow>, Error> {
    at.into_iter()
        .filter_map(|key| stored(ctx, &key).transpose())
        .map(|row| row.map(Stored::row))
        .collect()
}

pub(crate) fn put_message(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let key = (row.channel_id.clone(), row.seq);
    let before = MESSAGES.get(ctx, &key)?.map(|kept| kept.blocks);
    crate::attached::rewrite(ctx, before.as_deref(), row)?;
    crate::index::rewrite(ctx, before, row)?;
    MESSAGES.put(ctx, &key, &Stored::from(row.clone()));
    Ok(())
}

impl From<MsgRow> for Stored {
    fn from(row: MsgRow) -> Stored {
        let MsgRow {
            channel_id,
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
            channel_id,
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

pub(crate) fn stored(ctx: &QueryCtx, key: &(ChannelId, Seq)) -> Result<Option<Stored>, Error> {
    MESSAGES.get(ctx, key)
}

pub(crate) fn stored_between(
    ctx: &QueryCtx,
    channel_id: &str,
    lo: Seq,
    hi: Seq,
) -> Result<Vec<Stored>, Error> {
    let at = |seq: Seq| (channel_id.to_owned(), seq);
    let range = Range::new(MESSAGES.key(&at(lo)), Some(MESSAGES.key(&at(hi))));
    let rows = MESSAGES.scan(ctx, range)?.into_iter();
    Ok(rows.map(|(_, row)| row).collect())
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

impl Kind for ChannelRow {
    const KIND: &'static str = "chat.channel";
}

impl Kind for Emoji {
    const KIND: &'static str = "chat.emoji";
}

// A draft as chat keeps it beside its pieces: the thread root it answers under, the block and time
// it opened, what its author says it is doing, and how many pieces its text has.

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lease {
    pub(crate) holder: Principal,
    pub(crate) height: u64,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyPackageRow {
    pub(crate) device: Vec<u8>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) last_resort: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Swept {
    pub(crate) seq: u64,
    pub(crate) after_room: Option<ChannelId>,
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
