pub use crate::legacy::{ACCOUNT_KEYS, ACCOUNT_UPLOADS, SWEPT};
pub use crate::seats::SEATS;
use crate::{AccountNumber, Block, Emoji, MsgRow, Notices, Principal, Reaction, plain_text, tags};
use ::program::{BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use mls_groups::{ACCOUNT_POOLS, COMMITS, GROUPS, KEY_PACKAGES, POOL_UPLOADS, WELCOMES};
use store::{Kind, Map, Owned, Set};

pub type RootKey = String;
pub type Seq = u64;

pub const ACCESS: Map<RootKey, crate::Access> = Map::new("access/");
pub const HOOKS: Map<String, crate::Hooks> = Map::new("hooks/");
pub const HEARING: Map<String, crate::Tags> = Map::new("hearing/");
pub const MEMBERSHIP: Map<String, crate::Tags> = Map::new("membership/");
pub const NAMING: Map<String, crate::Tags> = Map::new("naming/");
pub const PART_LABELS: Map<String, crate::Tags> = Map::new("part-label/");
pub const PLACES_OF: Map<String, crate::Tags> = Map::new("place-of/");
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
pub const LISTENERS: Map<(RootKey, AccountNumber), u64> = Map::new("listener/");
pub const LISTENING: Set<(AccountNumber, RootKey)> = Set::new("listening/");
pub const POSTED: Map<(RootKey, Principal), Seq> = Map::new("posted/");
pub const POSTED_IN: Set<(AccountNumber, RootKey)> = Set::new("posted-in/");
pub const TAKING_PART: Map<(RootKey, Option<Seq>, Principal), Seq> = Map::new("taking-part/");
pub const INVOLVED_BY_TIP: Set<(AccountNumber, RootKey, u64, Option<Seq>)> =
    Set::new("involved-tip/");

pub const NOTICES: Map<(AccountNumber, RootKey), Notices> = Map::new("notices/");
pub const WATCHING: Set<(AccountNumber, RootKey)> = Set::new("watching/");
pub const LEASES: Map<(RootKey, Option<Seq>), Lease> = Map::new("lease/");
pub const PLACE_WATCHERS: Map<ProgramId, Vec<u8>> = Map::new("place-watcher/");
pub const NAMES: Map<ProgramId, crate::names::Name> = Map::new("program-name/");
pub const WORDS: Set<(String, u64, Seq, RootKey)> = Set::new("word/");
pub const ROOM_WORDS: Set<(RootKey, String, u64, Seq)> = Set::new("room-word/");
pub const ROOM_EPOCHS: Map<RootKey, u64> = Map::new("room-epoch/");
pub const WRAPS: Map<(RootKey, [u8; 32], u64), Wrapping> = Map::new("wrap/");
pub const SEALED_BODIES: Map<(RootKey, Seq), Body> = Map::new("sealed-body/");
pub const MLS_BODIES: Map<(RootKey, Seq), Vec<u8>> = Map::new("mls-body/");
pub type ArchiveEntry = (u64, u64, Vec<u8>);
pub const ARCHIVE: Map<(RootKey, AccountNumber, u64), ArchiveEntry> = Map::new("archive/");
pub const DEVICE_GENERATIONS: Map<String, u64> = Map::new("device-generation/");
pub const ARCHIVE_CHAINS: Map<(String, u64), Vec<u8>> = Map::new("archive-chain/");
pub const EMOJIS: Map<String, Owned<Emoji>> = Map::new("emoji/");
pub const ATTACHED: Map<(String, [u8; 32], RootKey, Seq), BlobId> = Map::new("attached/");
pub const SAVED: Set<(AccountNumber, u64, RootKey, Seq)> = Set::new("saved/");
pub const SAVED_AT: Map<(AccountNumber, RootKey, Seq), u64> = Map::new("saved-at/");
pub const PART_HEADS: Map<(RootKey, String), (u64, Seq)> = Map::new("part-head/");
pub const SEQ_PLACES: Map<(RootKey, Seq), String> = Map::new("seq-place/");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stored {
    pub root_key: RootKey,
    pub seq: Seq,
    message_id: String,
    pub author: Principal,
    height: u64,
    pub time: u64,
    pub blocks: Vec<Block>,
    deleted: bool,
    edited: bool,
    pub rev: u32,
    edited_at: Option<u64>,
    base_rev: Option<u32>,
    pub thread: Option<Seq>,
    reply_count: u64,
    last_reply_seq: Option<Seq>,
    reactions: Vec<(String, u64)>,
}

impl Stored {
    pub fn row(self) -> MsgRow {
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

pub fn newest_first(n: u64) -> u64 {
    u64::MAX - n
}

pub fn seq_key(root_key: &str) -> RootKey {
    crate::address::resource_key(root_key).to_owned()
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

pub struct Authored;

impl Kind for Authored {
    const KIND: &'static str = "chat.message";
}

impl Kind for Emoji {
    const KIND: &'static str = "chat.emoji";
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lease {
    pub holder: Principal,
    pub height: u64,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wrapping {
    pub wrapped: Vec<u8>,
    pub unopenable: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Body {
    pub epoch: u64,
    pub nonce: [u8; 24],
    pub ct: Vec<u8>,
}
