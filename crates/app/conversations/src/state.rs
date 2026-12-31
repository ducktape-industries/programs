//! Everything conversations keeps, declared once: each table's key and value types, and the one
//! place a message row is stored and read back. Every key leads with a resource's root key, so
//! "in this conversation" is one prefix scan.
use ::program::Range;
use ::program::schema::{Table, joined};
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, not_found};
pub(crate) use conversations_contract::{MESSAGE_IDS, Place, RootKey, Seq, newest_first};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use crate::legacy::{ACCOUNT_KEYS, ACCOUNT_UPLOADS};

pub use crate::seats::{DOORS, INDEXING, SEATS};

use store::{Item, Map, Owned, Renamed, Set};

use crate::waiting::{Brought, Changed, Words};
use crate::{
    AccountNumber, Block, Emoji, KeptDraft, MsgRow, Notices, Principal, Reaction, plain_text, tags,
};

pub const WRITTEN: Map<String, u8> = Map::new("written/");
pub const ACCESS: Map<RootKey, crate::Access> = Map::new("access/");
pub const HOOKS: Map<String, crate::Hooks> = Map::new("hooks/");
pub const HEARING: Map<String, crate::Tags> = Map::new("hearing/");
pub const MEMBERSHIP: Map<String, crate::Tags> = Map::new("membership/");
pub const NAMING: Map<String, crate::Tags> = Map::new("naming/");
pub const PART_LABELS: Map<String, crate::Tags> = Map::new("part-label/");
pub const PLACES_OF: Map<String, crate::Tags> = Map::new("place-of/");
pub const LINK_PLACES: Map<String, crate::Tags> = Map::new("link-place/");
pub const SEALINGS: Map<String, Sealing> = Map::new("sealing/");
pub const SWITCHES: Map<(String, crate::Switch), bool> = Map::new("switches/");
/// By the resource's program and key.
pub const MANNERS: Map<(String, RootKey), crate::asked::Manner> = Map::new("manner/");
pub const FOLLOWING: Set<(RootKey, AccountNumber)> = Set::new("following/");
pub const FOLLOWED: Set<(AccountNumber, RootKey)> = Set::new("followed/");
pub const HEADS: Map<RootKey, Seq> = Map::new("head/");
pub const MESSAGES: Map<(RootKey, Seq), Stored> = Map::new("stored/");
pub const CLIENTS: Map<(RootKey, Seq), String> = Map::new("client/");
pub const REACTIONS: Set<(RootKey, Seq, String, Principal)> = Set::new("reaction/");

pub const ROOTS: Set<(RootKey, Seq)> = Set::new("root/");
pub const REPLIES: Set<(RootKey, Seq, Seq)> = Set::new("reply/");
pub const LISTENERS: Map<(RootKey, AccountNumber), u64> = Map::new("listener/");
pub const LISTENING: Set<(AccountNumber, RootKey)> = Set::new("listening/");
pub const POSTED_IN: Set<(AccountNumber, RootKey)> = Set::new("posted-in/");
pub const TAKING_PART: Map<(RootKey, Option<Seq>, Principal), Seq> = Map::new("taking-part/");
pub const INVOLVED: Map<(AccountNumber, RootKey, Option<Seq>), Seq> = Map::new("involved/");
pub const INVOLVED_BY_TIP: Set<(AccountNumber, RootKey, u64, Option<Seq>)> =
    Set::new("involved-tip/");
pub const SPOKEN: Map<(RootKey, Option<Seq>, Option<AccountNumber>), Seq> = Map::new("spoken/");
pub const SPOKEN_BY_TIP: Set<(RootKey, Option<Seq>, u64, Option<AccountNumber>)> =
    Set::new("spoken-tip/");

pub const NOTICES: Map<(AccountNumber, RootKey), Notices> = Map::new("notices/");
pub const WATCHERS: Map<(RootKey, AccountNumber), u64> = Map::new("watcher/");
pub const WATCHING: Set<(AccountNumber, RootKey)> = Set::new("watching/");
pub const LEASES: Map<(RootKey, Option<Seq>), Lease> = Map::new("lease/");
pub const PLACE_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("place-watcher/");
pub const POST_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("post-watcher/");
pub const NAMES: Renamed = Renamed::new("program-name/");
pub const WORDS: Set<(String, u64, Seq, RootKey)> =
    Set::packed("word/", "words/").brought_by("words in packs");
pub const ROOM_WORDS: Set<(RootKey, String, u64, Seq)> =
    Set::packed("room-word/", "room-words/").brought_by("words of a room in packs");
pub const WAITING: Map<Place, Words> = Map::new("words-waiting/");
pub const CHANGED: Map<u64, Changed> = Map::new("words-changed/");
pub const BROUGHT: Item<Brought> = Item::new("words-brought");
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
pub const RESTARTS: Map<(RootKey, u64), Seq> = Map::new("restart/");
pub const EMOJIS: Map<String, Owned<Emoji>> = Map::new("emoji/");
pub const ATTACHED: Map<(String, [u8; 32], RootKey, Seq), BlobId> = Map::new("attached/");
pub const SAVED: Set<(AccountNumber, u64, RootKey, Seq)> = Set::new("saved/");
pub const SAVED_AT: Map<(AccountNumber, RootKey, Seq), u64> = Map::new("saved-at/");
pub const DRAFTS: Map<(AccountNumber, [u8; 32]), KeptDraft> = Map::new("draft/");
pub const DRAFT_LAST: Map<AccountNumber, u64> = Map::new("draft-last/");
pub const PART_HEADS: Map<(RootKey, String), (u64, Seq)> = Map::new("part-head/");
pub const SEQ_PLACES: Map<(RootKey, Seq), String> = Map::new("seq-place/");
pub const REPORTS: Map<u64, crate::ReportRow> = Map::new("report/");
pub const NEW_REPORTS: Item<u64> = Item::new("new-reports");

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + mls_groups::TABLES.len() + moves::TABLES.len() },
>(&[OWN, mls_groups::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    ACCESS.table(),
    MANNERS.table(),
    HOOKS.table(),
    HEARING.table(),
    MEMBERSHIP.table(),
    NAMING.table(),
    PART_LABELS.table(),
    PLACES_OF.table(),
    LINK_PLACES.table(),
    crate::linking::LINKING.table(),
    crate::linking::KEEPERS.table(),
    SEALINGS.table(),
    WRITTEN.table(),
    crate::thread_links::THREAD_LINKS.table(),
    crate::writers::WROTE.table(),
    crate::repliers::REPLIED.table(),
    FOLLOWING.table(),
    FOLLOWED.table(),
    HEADS.table(),
    MESSAGES.table(),
    MESSAGE_IDS.table(),
    CLIENTS.table(),
    LISTENERS.table(),
    crate::retired::LAST_RESPONDERS.table(),
    crate::retired::TURNS.table(),
    crate::retired::OWED_NEXT.table(),
    crate::retired::OWED.table(),
    crate::retired::OWED_AT.table(),
    TAKING_PART.table(),
    INVOLVED.table(),
    INVOLVED_BY_TIP.table(),
    SPOKEN.table(),
    SPOKEN_BY_TIP.table(),
    crate::started::STARTED.table(),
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
    MLS_BODIES.table(),
    crate::agent_words::AGENT_WORDS.table(),
    crate::agent_words::ENCRYPTED.table(),
    ARCHIVE.table(),
    ARCHIVE_CHAINS.table(),
    RESTARTS.table(),
    crate::across::ASKED.table(),
    crate::across::WAITING.table(),
    crate::across::REFUSED.table(),
    DEVICE_GENERATIONS.table(),
    ACCOUNT_KEYS.table(),
    ACCOUNT_UPLOADS.table(),
    ACCOUNT_GENERATIONS.table(),
    EMOJIS.table(),
    ATTACHED.table(),
    crate::attached::HOLDING.table(),
    crate::voices::VOICES.table(),
    crate::web_pages::WEB_PAGES.table(),
    SAVED_AT.table(),
    DRAFTS.table(),
    DRAFT_LAST.table(),
    PART_HEADS.table(),
    SEQ_PLACES.table(),
    SWITCHES.table(),
    DOORS.table(),
    SEATS.table(),
    INDEXING.table(),
    crate::thread_links::INDEXING.table(),
    crate::writers::NOTED.table(),
    crate::repliers::NOTED.table(),
    crate::refused::ASKED.table(),
    crate::refused::REFUSED.table(),
    SEALED_READERS.table(),
    REACTIONS.table(),
    ROOTS.table(),
    REPLIES.table(),
    LISTENING.table(),
    POSTED_IN.table(),
    WATCHING.table(),
    WORDS.table(),
    WORDS.packs_table(),
    ROOM_WORDS.table(),
    ROOM_WORDS.packs_table(),
    WAITING.table(),
    CHANGED.table(),
    BROUGHT.table(),
    SAVED.table(),
    REPORTS.table(),
    NEW_REPORTS.table(),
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
    pub(crate) deleted: bool,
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
    let read_as = match &before {
        Some(blocks) => {
            Some(crate::voices::worded(ctx, &row.root_key, row.seq, blocks)?.into_owned())
        }
        None => None,
    };
    crate::attached::rewrite(ctx, before.as_deref(), row)?;
    crate::web_pages::rewrite(ctx, before.as_deref(), row)?;
    crate::thread_links::rewrite(ctx, before.as_deref(), row);
    crate::writers::rewrite(ctx, row);
    crate::repliers::note(ctx, row)?;
    crate::index::rewrite(ctx, read_as, row)?;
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

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealing {
    pub(crate) sealed_only: crate::Tags,
    pub(crate) news: u8,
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
