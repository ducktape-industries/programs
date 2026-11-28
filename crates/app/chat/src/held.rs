//! What chat still holds of the message history it kept before conversations, and its hand-over:
//! a page at a time in one order (rows led by an account or a name, then each room's own, busiest
//! first, its head last, then what was only derived or kept), let go once conversations took it.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Origin, Principal, QueryCtx, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Block, Emoji, Held, Moved, MsgRow, Notices, Reaction};
use mls_groups::{COMMITS, DEVICE_GROUPS, DEVICE_KEY_PACKAGES, GROUPS, KEY_PACKAGES, WELCOMES};
use store::{Kind, Map, Owned, Set};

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
const REACTIONS: Set<(ChannelId, Seq, String, Principal)> = Set::new("reaction/");
const ROOTS: Set<(ChannelId, Seq)> = Set::new("root/");
pub(crate) const LISTENERS: Map<(ChannelId, AccountNumber), u64> = Map::new("listener/");
const LISTENING: Set<(AccountNumber, ChannelId)> = Set::new("listening/");
pub(crate) const NOTICES: Map<(AccountNumber, ChannelId), Notices> = Map::new("notices/");
pub(crate) const WATCHERS: Map<(ChannelId, AccountNumber), u64> = Map::new("watcher/");
const WATCHING: Set<(AccountNumber, ChannelId)> = Set::new("watching/");
const ROOM_WORDS: Set<(ChannelId, String, u64, Seq)> = Set::new("room-word/");
const WORDS: Set<(String, u64, Seq, ChannelId)> = Set::new("word/");
pub(crate) const ROOM_EPOCHS: Map<ChannelId, u64> = Map::new("room-epoch/");
pub(crate) const WRAPS: Map<(ChannelId, [u8; 32], u64), Wrapping> = Map::new("wrap/");
pub(crate) const SEALED_BODIES: Map<(ChannelId, Seq), Body> = Map::new("sealed-body/");
const SEALED_READERS: Set<(AccountNumber, ChannelId)> = Set::new("sealed-reader/");
pub(crate) const MLS_BODIES: Map<(ChannelId, Seq), Vec<u8>> = Map::new("mls-body/");
pub(crate) const EMOJIS: Map<String, Owned<Emoji, Emojis>> = Map::new("emoji/");
const SAVED: Set<(AccountNumber, u64, ChannelId, Seq)> = Set::new("saved/");
pub(crate) const SAVED_AT: Map<(AccountNumber, ChannelId, Seq), u64> = Map::new("saved-at/");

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
    gone: Vec<Vec<u8>>,
    moved: Option<Moved>,
    room: Option<String>,
}

impl Step {
    fn moved(moved: Moved, gone: Vec<Vec<u8>>) -> Step {
        Step {
            gone,
            moved: Some(moved),
            room: None,
        }
    }

    fn gone(key: Vec<u8>) -> Step {
        Step {
            gone: vec![key],
            moved: None,
            room: None,
        }
    }
}

struct Page {
    steps: Vec<Step>,
    limit: usize,
}

impl Page {
    fn left(&self) -> usize {
        self.limit - self.steps.len()
    }

    fn full(&self) -> bool {
        self.steps.len() >= self.limit
    }
}

fn from_conversations(origin: &Origin) -> bool {
    matches!(origin, Origin::Program(program) if program.as_str() == conversations::PROGRAM)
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

pub(crate) fn tell_ownership(ctx: &ExecCtx, op: &ownership::Op) -> Result<(), Error> {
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
    for step in page.steps {
        for key in step.gone {
            ctx.delete(key);
        }
        if let Some(room) = step.room {
            moved(ctx, &room)?;
        }
    }
    Ok(())
}

fn all_handed(ctx: &ExecCtx) -> Result<(), Error> {
    if holds_history(ctx)? {
        return Err(::program::wrong_state(
            "chat still holds history conversations has not taken",
        ));
    }
    let withdraw = ownership::Op::Withdraw {
        to: conversations::PROGRAM.into(),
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

fn raw(ctx: &QueryCtx, prefix: &str, page: &mut Page) {
    if page.full() {
        return;
    }
    let range = ::program::Range::prefix(prefix.as_bytes().to_vec()).limit(page.left() as u64);
    for entry in ctx.scan(range) {
        page.steps.push(Step::gone(entry.key));
    }
}

fn held_by_accounts(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    let every = |prefix: &str, page: &Page| {
        ::program::Range::prefix(prefix.as_bytes().to_vec()).limit(page.left() as u64)
    };
    for (name, emoji) in EMOJIS.scan(ctx, every(EMOJIS.prefix(), page))? {
        let moved = Moved::Emoji { emoji };
        page.steps.push(Step::moved(moved, vec![EMOJIS.key(&name)]));
    }
    if !page.full() {
        for ((account, room), notices) in NOTICES.scan(ctx, every(NOTICES.prefix(), page))? {
            let key = NOTICES.key(&(account, room.clone()));
            let moved = Moved::Notices {
                resource: resource(&room),
                account,
                notices,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        for (account, at, room, seq) in SAVED.scan(ctx, every(SAVED.prefix(), page))? {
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
            page.steps.push(Step::moved(moved, gone));
        }
    }
    if !page.full() {
        let readers = SEALED_READERS.scan(ctx, every(SEALED_READERS.prefix(), page))?;
        for (account, room) in readers {
            let key = SEALED_READERS.key(&(account, room.clone()));
            let moved = Moved::SealedReader {
                resource: resource(&room),
                account,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        let packages = DEVICE_KEY_PACKAGES.scan(ctx, every(DEVICE_KEY_PACKAGES.prefix(), page))?;
        for package in packages {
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
                    page.steps.push(Step::moved(moved, gone));
                }
                None => page.steps.push(Step::gone(indexed)),
            }
        }
    }
    if !page.full() {
        let groups = DEVICE_GROUPS.scan(ctx, every(DEVICE_GROUPS.prefix(), page))?;
        for (device, room) in groups {
            let key = DEVICE_GROUPS.key(&(device.clone(), room.clone()));
            let moved = Moved::DeviceGroup {
                device,
                resource: resource(&room),
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    Ok(())
}

fn room_whole(ctx: &QueryCtx, page: &mut Page, room: &str) -> Result<(), Error> {
    let room = room.to_owned();
    let ahead =
        |prefix: Vec<u8>, page: &Page| ::program::Range::prefix(prefix).limit(page.left() as u64);
    let in_room = |prefix: &str| {
        let mut key = prefix.as_bytes().to_vec();
        store::KeyCodec::encode_key(&room, &mut key);
        key
    };
    if !page.full() {
        let rows = MESSAGES.scan(ctx, ahead(in_room(MESSAGES.prefix()), page))?;
        for ((_, seq), stored) in rows {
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
            page.steps.push(Step::moved(moved, gone));
        }
    }
    if !page.full() {
        let rows = REACTIONS.scan(ctx, ahead(in_room(REACTIONS.prefix()), page))?;
        for (_, seq, emoji, by) in rows {
            let key = REACTIONS.key(&(room.clone(), seq, emoji.clone(), by.clone()));
            let moved = Moved::Reaction {
                resource: resource(&room),
                seq,
                emoji,
                by,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        let rows = LISTENERS.scan(ctx, ahead(in_room(LISTENERS.prefix()), page))?;
        for ((_, account), since) in rows {
            let gone = vec![
                LISTENERS.key(&(room.clone(), account)),
                LISTENING.key(&(account, room.clone())),
            ];
            let moved = Moved::Listener {
                resource: resource(&room),
                account,
                since,
            };
            page.steps.push(Step::moved(moved, gone));
        }
    }
    if !page.full() {
        let rows = WATCHERS.scan(ctx, ahead(in_room(WATCHERS.prefix()), page))?;
        for ((_, account), since) in rows {
            let gone = vec![
                WATCHERS.key(&(room.clone(), account)),
                WATCHING.key(&(account, room.clone())),
            ];
            let moved = Moved::Watcher {
                resource: resource(&room),
                account,
                since,
            };
            page.steps.push(Step::moved(moved, gone));
        }
    }
    if !page.full()
        && let Some(epoch) = ROOM_EPOCHS.get(ctx, &room)?
    {
        let moved = Moved::Epoch {
            resource: resource(&room),
            epoch,
        };
        page.steps
            .push(Step::moved(moved, vec![ROOM_EPOCHS.key(&room)]));
    }
    if !page.full() {
        let rows = WRAPS.scan(ctx, ahead(in_room(WRAPS.prefix()), page))?;
        for ((_, device, epoch), wrapping) in rows {
            let key = WRAPS.key(&(room.clone(), device, epoch));
            let moved = Moved::Wrap {
                resource: resource(&room),
                device,
                epoch,
                wrapped: wrapping.wrapped,
                unopenable: wrapping.unopenable,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        let rows = SEALED_BODIES.scan(ctx, ahead(in_room(SEALED_BODIES.prefix()), page))?;
        for ((_, seq), body) in rows {
            let key = SEALED_BODIES.key(&(room.clone(), seq));
            let moved = Moved::SealedBody {
                resource: resource(&room),
                seq,
                epoch: body.epoch,
                nonce: body.nonce,
                ct: body.ct,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        let rows = MLS_BODIES.scan(ctx, ahead(in_room(MLS_BODIES.prefix()), page))?;
        for ((_, seq), message) in rows {
            let key = MLS_BODIES.key(&(room.clone(), seq));
            let moved = Moved::MlsBody {
                resource: resource(&room),
                seq,
                message,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full()
        && let Some(group) = GROUPS.get(ctx, &room)?
    {
        let moved = Moved::Group {
            resource: resource(&room),
            group,
        };
        page.steps.push(Step::moved(moved, vec![GROUPS.key(&room)]));
    }
    if !page.full() {
        let rows = COMMITS.scan(ctx, ahead(in_room(COMMITS.prefix()), page))?;
        for ((_, epoch), commit) in rows {
            let key = COMMITS.key(&(room.clone(), epoch));
            let moved = Moved::Commit {
                resource: resource(&room),
                epoch,
                commit,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        let rows = WELCOMES.scan(ctx, ahead(in_room(WELCOMES.prefix()), page))?;
        for ((_, epoch), welcome) in rows {
            let key = WELCOMES.key(&(room.clone(), epoch));
            let moved = Moved::Welcome {
                resource: resource(&room),
                epoch,
                welcome,
            };
            page.steps.push(Step::moved(moved, vec![key]));
        }
    }
    if !page.full() {
        page.steps.push(Step {
            gone: vec![HEADS.key(&room)],
            moved: None,
            room: Some(room),
        });
    }
    Ok(())
}

fn swept(ctx: &QueryCtx, page: &mut Page) -> Result<(), Error> {
    if !page.full() {
        let range = ::program::Range::prefix(ROOM_WORDS.prefix().as_bytes().to_vec())
            .limit(page.left() as u64);
        for (room, word, time, seq) in ROOM_WORDS.scan(ctx, range)? {
            let gone = vec![
                ROOM_WORDS.key(&(room.clone(), word.clone(), time, seq)),
                WORDS.key(&(word, time, seq, room)),
            ];
            page.steps.push(Step {
                gone,
                moved: None,
                room: None,
            });
        }
    }
    raw(ctx, KEY_PACKAGES.prefix(), page);
    for prefix in LET_GO {
        raw(ctx, prefix, page);
    }
    raw(ctx, "mls-swept", page);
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
        .map(|prefix| {
            ctx.scan(::program::Range::prefix(prefix.as_bytes().to_vec()))
                .len()
        })
        .sum()
    }
}
