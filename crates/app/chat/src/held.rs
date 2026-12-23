//! What chat still holds of the history it kept before conversations, and its hand-over: a page at
//! a time in one order (rows led by an account or a name, then each room's own, busiest first, its
//! head last, then what was only derived or kept), each from where the last handed one ended.
use std::cmp::Ordering;
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Origin, Principal, QueryCtx, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{Block, Emoji, Held, Moved, MsgRow, Notices, Reaction};
use mls_groups::{COMMITS, DEVICE_GROUPS, DEVICE_KEY_PACKAGES, GROUPS, KEY_PACKAGES, WELCOMES};
use store::{Item, Kind, Map, Owned, Set};

use crate::discussed::{follow, resource, retell};
use crate::state::MEMBERS;

type ChannelId = String;
type Seq = u64;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stored {
    channel_id: ChannelId,
    seq: Seq,
    message_id: String,
    author: Principal,
    height: u64,
    time: u64,
    blocks: Vec<Block>,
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

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Wrapping {
    wrapped: Vec<u8>,
    unopenable: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Body {
    epoch: u64,
    nonce: [u8; 24],
    ct: Vec<u8>,
}

pub(crate) struct Authored;

impl Kind for Authored {
    const KIND: &'static str = "chat.message";
}

pub(crate) struct Emojis;

impl Kind for Emojis {
    const KIND: &'static str = "chat.emoji";
}

pub(crate) const HEADS: Map<ChannelId, Seq> = Map::new("head/");
pub(crate) const MESSAGES: Map<(ChannelId, Seq), Stored> = Map::new("stored/");
pub(crate) const MESSAGE_IDS: Map<String, Owned<(ChannelId, Seq), Authored>> =
    Map::new("message-id/");
pub(crate) const CLIENTS: Map<(ChannelId, Seq), String> = Map::new("client/");
pub(crate) const REACTIONS: Set<(ChannelId, Seq, String, Principal)> = Set::new("reaction/");
pub(crate) const ROOTS: Set<(ChannelId, Seq)> = Set::new("root/");
pub(crate) const LISTENERS: Map<(ChannelId, AccountNumber), u64> = Map::new("listener/");
pub(crate) const LISTENING: Set<(AccountNumber, ChannelId)> = Set::new("listening/");
pub(crate) const NOTICES: Map<(AccountNumber, ChannelId), Notices> = Map::new("notices/");
pub(crate) const WATCHERS: Map<(ChannelId, AccountNumber), u64> = Map::new("watcher/");
pub(crate) const WATCHING: Set<(AccountNumber, ChannelId)> = Set::new("watching/");
pub(crate) const ROOM_WORDS: Set<(ChannelId, String, u64, Seq)> = Set::new("room-word/");
pub(crate) const WORDS: Set<(String, u64, Seq, ChannelId)> = Set::new("word/");
pub(crate) const ROOM_EPOCHS: Map<ChannelId, u64> = Map::new("room-epoch/");
pub(crate) const WRAPS: Map<(ChannelId, [u8; 32], u64), Wrapping> = Map::new("wrap/");
pub(crate) const SEALED_BODIES: Map<(ChannelId, Seq), Body> = Map::new("sealed-body/");
pub(crate) const SEALED_READERS: Set<(AccountNumber, ChannelId)> = Set::new("sealed-reader/");
pub(crate) const MLS_BODIES: Map<(ChannelId, Seq), Vec<u8>> = Map::new("mls-body/");
pub(crate) const EMOJIS: Map<String, Owned<Emoji, Emojis>> = Map::new("emoji/");
pub(crate) const SAVED: Set<(AccountNumber, u64, ChannelId, Seq)> = Set::new("saved/");
pub(crate) const SAVED_AT: Map<(AccountNumber, ChannelId, Seq), u64> = Map::new("saved-at/");
pub(crate) const HANDED_THROUGH: Item<HandedThrough> = Item::new("handed-through");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) enum HandStage {
    Accounts(u8),
    Room(ChannelId, u8),
    Swept(u8),
}

impl HandStage {
    fn against(&self, handed: &HandStage) -> Ordering {
        match (self, handed) {
            (HandStage::Room(room, table), HandStage::Room(handed_room, handed_table)) => {
                let same_room = room == handed_room;
                if same_room {
                    table.cmp(handed_table)
                } else {
                    Ordering::Greater
                }
            }
            _ => self.place().cmp(&handed.place()),
        }
    }

    fn place(&self) -> (u8, u8) {
        match self {
            HandStage::Accounts(table) => (0, *table),
            HandStage::Room(_, table) => (1, *table),
            HandStage::Swept(table) => (2, *table),
        }
    }
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandedThrough {
    stage: HandStage,
    key: Vec<u8>,
}

// What conversations derives as it writes, and what asks and holds kept: let go, never handed.
const LET_GO: [&str; 16] = [
    "reply/",
    "answered/",
    "participant/",
    "posted/",
    "mentioned/",
    "lease/",
    "root/",
    "attached/",
    "posted-in/",
    "open-ask/",
    "ask-thread/",
    "waiting-since/",
    "answers/",
    "place-watcher/",
    "posted-in-filled",
    "index-built",
];

struct Step {
    at: HandedThrough,
    gone: Vec<Vec<u8>>,
    moved: Option<Moved>,
    room: Option<String>,
}

enum Resume {
    Done,
    Fresh,
    After(Vec<u8>),
}

struct Page {
    steps: Vec<Step>,
    limit: usize,
    handed_through: Option<HandedThrough>,
}

impl Page {
    fn left(&self) -> usize {
        self.limit - self.steps.len()
    }

    fn full(&self) -> bool {
        self.steps.len() >= self.limit
    }

    fn resume(&self, stage: &HandStage) -> Resume {
        if self.full() {
            return Resume::Done;
        }
        let Some(handed) = &self.handed_through else {
            return Resume::Fresh;
        };
        match stage.against(&handed.stage) {
            Ordering::Less => Resume::Done,
            Ordering::Equal => Resume::After(handed.key.clone()),
            Ordering::Greater => Resume::Fresh,
        }
    }

    fn range(&self, stage: &HandStage, prefix: impl Into<Vec<u8>>) -> Option<::program::Range> {
        let range = ::program::Range::prefix(prefix.into()).limit(self.left() as u64);
        match self.resume(stage) {
            Resume::Done => None,
            Resume::Fresh => Some(range),
            Resume::After(key) => Some(range.after(key)),
        }
    }

    fn takes_point(&self, stage: &HandStage) -> bool {
        matches!(self.resume(stage), Resume::Fresh)
    }

    fn push(&mut self, stage: &HandStage, moved: Option<Moved>, gone: Vec<Vec<u8>>) {
        let key = gone.first().cloned().unwrap_or_default();
        let at = HandedThrough {
            stage: stage.clone(),
            key,
        };
        self.steps.push(Step {
            at,
            gone,
            moved,
            room: None,
        });
    }

    fn close_room(&mut self, stage: &HandStage, room: &str) {
        self.push(stage, None, vec![HEADS.key(&room.to_owned())]);
        if let Some(step) = self.steps.last_mut() {
            step.room = Some(room.to_owned());
        }
    }
}

fn from_conversations(origin: &Origin) -> bool {
    matches!(origin, Origin::Program(program) if program.as_str() == conversations_contract::PROGRAM)
}

pub(crate) fn holds(ctx: &QueryCtx, message_id: &str) -> Result<bool, Error> {
    Ok(MESSAGE_IDS.has(ctx, &message_id.to_owned()))
}

pub(crate) fn moving(ctx: &QueryCtx, room: &str) -> bool {
    HEADS.has(ctx, &room.to_owned())
}

pub(crate) fn holds_history(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(!page(ctx, 1)?.steps.is_empty())
}

pub(crate) fn tell_ownership(ctx: &ExecCtx, op: &ownership_contract::Op) -> Result<(), Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, op, ::program::Reply::None);
    Ok(())
}

pub(crate) fn held(ctx: &QueryCtx, limit: u32) -> Result<Held, Error> {
    if !from_conversations(&ctx.env().origin) {
        return Err(unauthorized(
            "chat hands its older history only to conversations",
        ));
    }
    let page = page(ctx, limit)?;
    let through = through(&page);
    let rows = page
        .steps
        .into_iter()
        .filter_map(|step| step.moved)
        .collect();
    Ok(Held { rows, through })
}

pub(crate) fn handed(ctx: &ExecCtx, through: Vec<u8>) -> Result<(), Error> {
    if !from_conversations(&ctx.env().origin) {
        return Err(unauthorized(
            "only conversations tells chat what it took over",
        ));
    }
    if through.is_empty() {
        return all_handed(ctx);
    }
    let (limit, _): (u32, Vec<u8>) = abi::decode(&through)
        .map_err(|_| ::program::invalid("through names the page conversations took"))?;
    let page = page(ctx, limit)?;
    if self::through(&page) != through {
        return Err(::program::wrong_state(
            "chat holds another page than the one conversations took",
        ));
    }
    let handed_through = page.steps.last().map(|step| step.at.clone());
    for step in page.steps {
        for key in step.gone {
            ctx.delete(key);
        }
        if let Some(room) = step.room {
            moved(ctx, &room)?;
        }
    }
    if let Some(mark) = handed_through {
        HANDED_THROUGH.put(ctx, &mark);
    }
    Ok(())
}

pub(crate) fn all_handed(ctx: &ExecCtx) -> Result<(), Error> {
    if holds_history(ctx)? {
        return Err(::program::wrong_state(
            "chat still holds history conversations has not taken",
        ));
    }
    ctx.delete(HANDED_THROUGH.key());
    let withdraw = ownership_contract::Op::Withdraw {
        to: conversations_contract::PROGRAM.into(),
    };
    tell_ownership(ctx, &withdraw)
}

fn through(page: &Page) -> Vec<u8> {
    if page.steps.is_empty() {
        return Vec::new();
    }
    let last = page
        .steps
        .last()
        .and_then(|step| step.gone.first().cloned())
        .unwrap_or_default();
    abi::encode(&(page.limit as u32, last))
}

fn moved(ctx: &ExecCtx, room: &str) -> Result<(), Error> {
    let channel = crate::state::channel(ctx, room)?;
    let seats = MEMBERS.scan(ctx, MEMBERS.prefix_of(&room.to_owned()))?;
    let mut followers: BTreeSet<Principal> = seats.into_iter().map(|((_, who), _)| who).collect();
    followers.insert(channel.owner);
    for who in &followers {
        follow(ctx, room, who, true);
    }
    retell(ctx, room);
    Ok(())
}

fn page(ctx: &QueryCtx, limit: u32) -> Result<Page, Error> {
    let mut page = Page {
        steps: Vec::new(),
        limit: limit as usize,
        handed_through: HANDED_THROUGH.get(ctx)?,
    };
    held_by_accounts(ctx, &mut page)?;
    let mut heads = HEADS.all(ctx)?;
    heads.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    for (room, _) in heads {
        if page.full() {
            break;
        }
        room_whole(ctx, &mut page, &room)?;
    }
    swept(ctx, &mut page)?;
    Ok(page)
}

fn raw(ctx: &QueryCtx, stage: HandStage, prefix: &str, page: &mut Page) {
    let Some(range) = page.range(&stage, prefix) else {
        return;
    };
    for entry in ctx.scan(range) {
        page.push(&stage, None, vec![entry.key]);
    }
}

fn held_by_accounts(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    let emojis = HandStage::Accounts(0);
    if let Some(range) = page.range(&emojis, EMOJIS.prefix()) {
        for (name, emoji) in EMOJIS.scan(ctx, range)? {
            let moved = Moved::Emoji { emoji };
            page.push(&emojis, Some(moved), vec![EMOJIS.key(&name)]);
        }
    }
    let notices_of = HandStage::Accounts(1);
    if let Some(range) = page.range(&notices_of, NOTICES.prefix()) {
        for ((account, room), notices) in NOTICES.scan(ctx, range)? {
            let key = NOTICES.key(&(account, room.clone()));
            let moved = Moved::Notices {
                resource: resource(&room),
                account,
                notices,
            };
            page.push(&notices_of, Some(moved), vec![key]);
        }
    }
    let saved = HandStage::Accounts(2);
    if let Some(range) = page.range(&saved, SAVED.prefix()) {
        for (account, at, room, seq) in SAVED.scan(ctx, range)? {
            let gone = vec![
                SAVED.key(&(account, at, room.clone(), seq)),
                SAVED_AT.key(&(account, room.clone(), seq)),
            ];
            let moved = Moved::Saved {
                resource: resource(&room),
                account,
                at,
                seq,
            };
            page.push(&saved, Some(moved), gone);
        }
    }
    let readers = HandStage::Accounts(3);
    if let Some(range) = page.range(&readers, SEALED_READERS.prefix()) {
        for (account, room) in SEALED_READERS.scan(ctx, range)? {
            let key = SEALED_READERS.key(&(account, room.clone()));
            let moved = Moved::SealedReader {
                resource: resource(&room),
                account,
            };
            page.push(&readers, Some(moved), vec![key]);
        }
    }
    let key_packages = HandStage::Accounts(4);
    if let Some(range) = page.range(&key_packages, DEVICE_KEY_PACKAGES.prefix()) {
        for package in DEVICE_KEY_PACKAGES.scan(ctx, range)? {
            let hash = package.3;
            let indexed = DEVICE_KEY_PACKAGES.key(&package);
            match KEY_PACKAGES.get(ctx, &hash)? {
                Some(row) => {
                    let moved = Moved::KeyPackage {
                        device: row.device,
                        bytes: row.bytes,
                        last_resort: row.last_resort,
                    };
                    let gone = vec![indexed, KEY_PACKAGES.key(&hash)];
                    page.push(&key_packages, Some(moved), gone);
                }
                None => page.push(&key_packages, None, vec![indexed]),
            }
        }
    }
    let device_groups = HandStage::Accounts(5);
    if let Some(range) = page.range(&device_groups, DEVICE_GROUPS.prefix()) {
        for (device, room) in DEVICE_GROUPS.scan(ctx, range)? {
            let key = DEVICE_GROUPS.key(&(device.clone(), room.clone()));
            let moved = Moved::DeviceGroup {
                device,
                resource: resource(&room),
            };
            page.push(&device_groups, Some(moved), vec![key]);
        }
    }
    Ok(())
}

fn room_whole(ctx: &QueryCtx, page: &mut Page, room: &str) -> Result<(), Error> {
    let room = room.to_owned();
    let stage = |table: u8| HandStage::Room(room.clone(), table);
    let in_room = |prefix: &str| {
        let mut key = prefix.as_bytes().to_vec();
        store::KeyCodec::encode_key(&room, &mut key);
        key
    };
    let messages = stage(0);
    if let Some(range) = page.range(&messages, in_room(MESSAGES.prefix())) {
        for ((_, seq), stored) in MESSAGES.scan(ctx, range)? {
            let client = CLIENTS.get(ctx, &(room.clone(), seq))?;
            let in_timeline =
                stored.thread.is_some() && ROOTS.has(ctx, &(room.clone(), u64::MAX - seq));
            let gone = vec![
                MESSAGES.key(&(room.clone(), seq)),
                MESSAGE_IDS.key(&stored.message_id),
                CLIENTS.key(&(room.clone(), seq)),
            ];
            let moved = Moved::Message {
                row: row(&room, stored),
                in_timeline,
                client,
            };
            page.push(&messages, Some(moved), gone);
        }
    }
    let reactions = stage(1);
    if let Some(range) = page.range(&reactions, in_room(REACTIONS.prefix())) {
        for (_, seq, emoji, by) in REACTIONS.scan(ctx, range)? {
            let key = REACTIONS.key(&(room.clone(), seq, emoji.clone(), by.clone()));
            let moved = Moved::Reaction {
                resource: resource(&room),
                seq,
                emoji,
                by,
            };
            page.push(&reactions, Some(moved), vec![key]);
        }
    }
    let listeners = stage(2);
    if let Some(range) = page.range(&listeners, in_room(LISTENERS.prefix())) {
        for ((_, account), since) in LISTENERS.scan(ctx, range)? {
            let gone = vec![
                LISTENERS.key(&(room.clone(), account)),
                LISTENING.key(&(account, room.clone())),
            ];
            let moved = Moved::Listener {
                resource: resource(&room),
                account,
                since,
            };
            page.push(&listeners, Some(moved), gone);
        }
    }
    let watchers = stage(3);
    if let Some(range) = page.range(&watchers, in_room(WATCHERS.prefix())) {
        for ((_, account), since) in WATCHERS.scan(ctx, range)? {
            let gone = vec![
                WATCHERS.key(&(room.clone(), account)),
                WATCHING.key(&(account, room.clone())),
            ];
            let moved = Moved::Watcher {
                resource: resource(&room),
                account,
                since,
            };
            page.push(&watchers, Some(moved), gone);
        }
    }
    let epochs = stage(4);
    let room_epoch = match page.takes_point(&epochs) {
        true => ROOM_EPOCHS.get(ctx, &room)?,
        false => None,
    };
    if let Some(epoch) = room_epoch {
        let moved = Moved::Epoch {
            resource: resource(&room),
            epoch,
        };
        page.push(&epochs, Some(moved), vec![ROOM_EPOCHS.key(&room)]);
    }
    let wraps = stage(5);
    if let Some(range) = page.range(&wraps, in_room(WRAPS.prefix())) {
        for ((_, device, epoch), wrapping) in WRAPS.scan(ctx, range)? {
            let key = WRAPS.key(&(room.clone(), device, epoch));
            let moved = Moved::Wrap {
                resource: resource(&room),
                device,
                epoch,
                wrapped: wrapping.wrapped,
                unopenable: wrapping.unopenable,
            };
            page.push(&wraps, Some(moved), vec![key]);
        }
    }
    let sealed_bodies = stage(6);
    if let Some(range) = page.range(&sealed_bodies, in_room(SEALED_BODIES.prefix())) {
        for ((_, seq), body) in SEALED_BODIES.scan(ctx, range)? {
            let key = SEALED_BODIES.key(&(room.clone(), seq));
            let moved = Moved::SealedBody {
                resource: resource(&room),
                seq,
                epoch: body.epoch,
                nonce: body.nonce,
                ct: body.ct,
            };
            page.push(&sealed_bodies, Some(moved), vec![key]);
        }
    }
    let mls_bodies = stage(7);
    if let Some(range) = page.range(&mls_bodies, in_room(MLS_BODIES.prefix())) {
        for ((_, seq), message) in MLS_BODIES.scan(ctx, range)? {
            let key = MLS_BODIES.key(&(room.clone(), seq));
            let moved = Moved::MlsBody {
                resource: resource(&room),
                seq,
                message,
            };
            page.push(&mls_bodies, Some(moved), vec![key]);
        }
    }
    let groups = stage(8);
    let room_group = match page.takes_point(&groups) {
        true => GROUPS.get(ctx, &room)?,
        false => None,
    };
    if let Some(group) = room_group {
        let moved = Moved::Group {
            resource: resource(&room),
            group,
        };
        page.push(&groups, Some(moved), vec![GROUPS.key(&room)]);
    }
    let commits = stage(9);
    if let Some(range) = page.range(&commits, in_room(COMMITS.prefix())) {
        for ((_, epoch), commit) in COMMITS.scan(ctx, range)? {
            let key = COMMITS.key(&(room.clone(), epoch));
            let moved = Moved::Commit {
                resource: resource(&room),
                epoch,
                commit,
            };
            page.push(&commits, Some(moved), vec![key]);
        }
    }
    let welcomes = stage(10);
    if let Some(range) = page.range(&welcomes, in_room(WELCOMES.prefix())) {
        for ((_, epoch), welcome) in WELCOMES.scan(ctx, range)? {
            let key = WELCOMES.key(&(room.clone(), epoch));
            let moved = Moved::Welcome {
                resource: resource(&room),
                epoch,
                welcome,
            };
            page.push(&welcomes, Some(moved), vec![key]);
        }
    }
    let head = stage(11);
    if page.takes_point(&head) {
        page.close_room(&head, &room);
    }
    Ok(())
}

fn swept(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    let words = HandStage::Swept(0);
    if let Some(range) = page.range(&words, ROOM_WORDS.prefix()) {
        for (room, word, time, seq) in ROOM_WORDS.scan(ctx, range)? {
            let gone = vec![
                ROOM_WORDS.key(&(room.clone(), word.clone(), time, seq)),
                WORDS.key(&(word, time, seq, room)),
            ];
            page.push(&words, None, gone);
        }
    }
    raw(ctx, HandStage::Swept(1), KEY_PACKAGES.prefix(), page);
    for (place, prefix) in (2u8..).zip(LET_GO) {
        raw(ctx, HandStage::Swept(place), prefix, page);
    }
    raw(
        ctx,
        HandStage::Swept(2 + LET_GO.len() as u8),
        "mls-swept",
        page,
    );
    Ok(())
}

fn row(room: &str, stored: Stored) -> MsgRow {
    MsgRow {
        root_key: resource(room).key(),
        seq: stored.seq,
        message_id: stored.message_id,
        author: stored.author,
        height: stored.height,
        time: stored.time,
        blocks: stored.blocks,
        text: String::new(),
        deleted: stored.deleted,
        edited: stored.edited,
        rev: stored.rev,
        edited_at: stored.edited_at,
        base_rev: stored.base_rev,
        thread: stored.thread,
        reply_count: stored.reply_count,
        last_reply_seq: stored.last_reply_seq,
        reactions: (stored.reactions.into_iter())
            .map(|(emoji, count)| Reaction {
                emoji,
                count,
                reacted_by_me: false,
            })
            .collect(),
        tags: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod seed {
    use super::*;

    pub(crate) fn message(
        ctx: &ExecCtx,
        room: &str,
        seq: Seq,
        author: Principal,
        text: &str,
        thread: Option<Seq>,
    ) {
        let stored = Stored {
            channel_id: room.to_owned(),
            seq,
            message_id: format!("{room}-{seq}"),
            author,
            height: seq,
            time: 1_000 + seq,
            blocks: conversations::parse_message(text),
            deleted: false,
            edited: false,
            rev: 0,
            edited_at: None,
            base_rev: None,
            thread,
            reply_count: 0,
            last_reply_seq: None,
            reactions: Vec::new(),
        };
        MESSAGES.put(ctx, &(room.to_owned(), seq), &stored);
        ctx.set(
            MESSAGE_IDS.key(&stored.message_id),
            abi::encode(&(room.to_owned(), seq)),
        );
        if thread.is_none() {
            ROOTS.insert(ctx, &(room.to_owned(), u64::MAX - seq));
        }
        let head = HEADS.get(ctx, &room.to_owned()).ok().flatten().unwrap_or(0);
        HEADS.put(ctx, &room.to_owned(), &head.max(seq));
    }

    pub(crate) fn emoji(ctx: &ExecCtx, name: &str, added_by: Principal) {
        let image = ctx
            .blob_put(::program::HashKind::Sha256, "emoji", name.as_bytes())
            .unwrap();
        let emoji = Emoji {
            name: name.to_owned(),
            image,
            added_by,
            added_at: 1_000,
        };
        ctx.set(EMOJIS.key(&name.to_owned()), abi::encode(&emoji));
    }

    pub(crate) fn word(ctx: &ExecCtx, room: &str, word: &str, seq: Seq) {
        ROOM_WORDS.insert(ctx, &(room.to_owned(), word.to_owned(), 1_000 + seq, seq));
        WORDS.insert(ctx, &(word.to_owned(), 1_000 + seq, seq, room.to_owned()));
    }

    pub(crate) fn listener(ctx: &ExecCtx, room: &str, account: AccountNumber) {
        LISTENERS.put(ctx, &(room.to_owned(), account), &1);
        LISTENING.insert(ctx, &(account, room.to_owned()));
    }

    pub(crate) fn notices(ctx: &ExecCtx, room: &str, account: AccountNumber, notices: Notices) {
        NOTICES.put(ctx, &(account, room.to_owned()), &notices);
    }

    pub(crate) fn open_ask(ctx: &ExecCtx, room: &str, account: AccountNumber) {
        ctx.set(
            {
                let mut key = b"open-ask/".to_vec();
                store::KeyCodec::encode_key(&(account, room.to_owned(), 1u64, 1u64), &mut key);
                key
            },
            abi::encode(&0u64),
        );
    }

    pub(crate) fn left(ctx: &QueryCtx) -> usize {
        [
            "head/",
            "stored/",
            "message-id/",
            "listener/",
            "listening/",
            "notices/",
            "root/",
            "open-ask/",
            "room-word/",
            "word/",
        ]
        .iter()
        .map(|prefix| ctx.scan(::program::Range::prefix(prefix.as_bytes())).len())
        .sum()
    }
}
