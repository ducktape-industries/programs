//! Writes from another network that attach files: a write waits only for its own files and for a
//! message it names that still waits here, each chunk is fetched once per link, the files are put in
//! files here, and the write lands naming this network's copy; a file not fetched stays as named.
//! The packet a waiting write came in is answered (crosspond's Later, Settle) as the write lands.
use std::collections::BTreeMap;

use ::program::{
    Cause, Error, ExecCtx, MessageId, Outcome, Principal, QueryCtx, Reply as Answer, unauthorized,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::message::Attachment;
use conversations_contract::{Block, Carried};
use crosspond_contract as role;
use messaging_protocol::File;
use protocol::Protocol as _;
use store::{Map, Set};

use crate::{BlobId, LinkId, Op};

type Room = String;
type Line = String;
type Fetch = (LinkId, [u8; 32]);
type Source = (LinkId, String, [u8; 32]);
type Kept = (String, [u8; 32]);

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Fetching,
    Putting,
    Ready,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Arriving {
    pub(crate) link: LinkId,
    pub(crate) author: Principal,
    pub(crate) write: Carried,
    pub(crate) files: Vec<File>,
    pub(crate) missing: Vec<[u8; 32]>,
    pub(crate) lost: Vec<[u8; 32]>,
    pub(crate) stage: Stage,
}

pub(crate) const LINES: Map<(Room, Line), (u64, u64)> = Map::new("arriving-line/");
pub(crate) const ARRIVING: Map<(Room, Line, u64), Arriving> = Map::new("arriving/");
pub(crate) const PLACED: Map<(Room, String), Line> = Map::new("arriving-placed/");
pub(crate) const WAITING: Set<(Fetch, Room, Line, u64)> = Set::new("arriving-wait/");
pub(crate) const PUTTING: Map<u64, (Room, Line, u64)> = Map::new("arriving-put/");
pub(crate) const LANDED: Map<Source, Kept> = Map::new("arriving-landed/");
pub(crate) const ANSWERS: Map<(Room, Line, u64), u64> = Map::new("arriving-answers/");
pub(crate) const RELAYED: Map<u64, u64> = Map::new("arriving-relayed/");

fn landed_key(link: LinkId, file: &File) -> Source {
    (link, file.path.clone(), file.snapshot)
}

fn posted(write: &Carried) -> Option<&str> {
    match write {
        Carried::Post { message_id, .. }
        | Carried::Notify { message_id, .. }
        | Carried::Sealed { message_id, .. } => Some(message_id),
        _ => None,
    }
}

fn line_of(ctx: &QueryCtx, room: &str, write: &Carried) -> Result<Line, Error> {
    let (own, named) = match write {
        Carried::Post {
            thread, message_id, ..
        }
        | Carried::Notify {
            thread, message_id, ..
        }
        | Carried::Sealed {
            thread, message_id, ..
        } => (message_id, thread.as_ref()),
        Carried::Edit { message_id, .. }
        | Carried::Delete { message_id }
        | Carried::React { message_id, .. } => (message_id, Some(message_id)),
    };
    if let Some(named) = named {
        let placed = PLACED.get(ctx, &(room.to_owned(), named.clone()))?;
        if let Some(line) = placed {
            return Ok(line);
        }
        let waits = LINES.has(ctx, &(room.to_owned(), named.clone()));
        if waits {
            return Ok(named.clone());
        }
    }
    Ok(own.clone())
}

pub(crate) fn arrive(
    ctx: &ExecCtx,
    room: &str,
    link: LinkId,
    author: &Principal,
    write: Carried,
    files: Vec<File>,
) -> Result<(), Error> {
    let room = room.to_owned();
    let line = line_of(ctx, &room, &write)?;
    let key = (room.clone(), line.clone());
    let (first, next) = LINES.get(ctx, &key)?.unwrap_or((0, 0));
    let line_is_empty = first == next;
    let all_landed = files
        .iter()
        .all(|file| LANDED.has(ctx, &landed_key(link, file)));
    let lands_now = line_is_empty && all_landed;
    if lands_now {
        let write = relocated(ctx, link, write)?;
        relay(ctx, &room, author, write, Answer::None);
        return Ok(());
    }
    let mut missing = Vec::new();
    for file in &files {
        if LANDED.has(ctx, &landed_key(link, file)) {
            continue;
        }
        for chunk in &file.chunks {
            let held = ctx
                .blob_stat(BlobId::Sha256(chunk.sha256))
                .is_some_and(|header| header.len == chunk.len);
            let counted = missing.contains(&chunk.sha256);
            let skipped = held || counted;
            if skipped {
                continue;
            }
            let asked_over_link = WAITING.prefix_of(&(link, chunk.sha256)).limit(1);
            let asked = !WAITING.scan(ctx, asked_over_link)?.is_empty();
            if !asked {
                request(ctx, link, chunk.sha256, chunk.len)?;
            }
            let waiting = ((link, chunk.sha256), room.clone(), line.clone(), next);
            WAITING.insert(ctx, &waiting);
            missing.push(chunk.sha256);
        }
    }
    if let Some(own) = posted(&write) {
        PLACED.put(ctx, &(room.clone(), own.to_owned()), &line);
    }
    let arriving = Arriving {
        link,
        author: author.clone(),
        write,
        files,
        missing,
        lost: Vec::new(),
        stage: Stage::Fetching,
    };
    let at = (room.clone(), line.clone(), next);
    ARRIVING.put(ctx, &at, &arriving);
    if let Some(message) = packet_run_here(ctx) {
        ANSWERS.put(ctx, &at, &message);
        let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
        ctx.emit(crosspond, &role::Op::Later { message }, Answer::None);
    }
    LINES.put(ctx, &key, &(first, next + 1));
    advance(ctx, &room, &line)
}

fn packet_run_here(ctx: &QueryCtx) -> Option<u64> {
    let crosspond = crate::linked::by_crosspond(ctx)?;
    match &ctx.env().cause {
        Cause::Message(id) if id.program == crosspond => Some(id.seq),
        _ => None,
    }
}

fn request(ctx: &ExecCtx, link: LinkId, sha256: [u8; 32], len: u64) -> Result<(), Error> {
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let asked = role::Op::Request {
        link,
        port: messaging_protocol::Op::ROLE.to_owned(),
        blob: BlobId::Sha256(sha256),
        len,
        told: Some(fetched_told(link)),
    };
    ctx.emit(crosspond, &asked, Answer::None);
    Ok(())
}

fn fetched_told(link: LinkId) -> Vec<u8> {
    let unknown = role::Carried {
        request: 0,
        blob: BlobId::Sha256([0; 32]),
        state: role::Carrying::Open,
    };
    let whole = abi::encode(&Op::Fetched {
        link,
        request: unknown.request,
        blob: unknown.blob,
        state: unknown.state.clone(),
    });
    let tail = abi::encode(&unknown).len();
    whole[..whole.len() - tail].to_vec()
}

pub(crate) fn fetched(
    ctx: &ExecCtx,
    link: LinkId,
    blob: BlobId,
    state: role::Carrying,
) -> Result<(), Error> {
    if crate::linked::by_crosspond(ctx).is_none() {
        return Err(unauthorized(
            "only crosspond tells chat what became of a chunk it fetches",
        ));
    }
    let BlobId::Sha256(sha256) = blob else {
        return Ok(());
    };
    let received = state == role::Carrying::Received;
    let mut lines: Vec<(Room, Line)> = Vec::new();
    let waiters = WAITING.scan(ctx, WAITING.prefix_of(&(link, sha256)))?;
    for (asked, room, line, seq) in waiters {
        WAITING.remove(ctx, &(asked, room.clone(), line.clone(), seq));
        let at = (room.clone(), line.clone(), seq);
        if let Some(mut arriving) = ARRIVING.get(ctx, &at)? {
            arriving.missing.retain(|chunk| *chunk != sha256);
            if !received {
                arriving.lost.push(sha256);
            }
            ARRIVING.put(ctx, &at, &arriving);
        }
        let waited_in = (room, line);
        if !lines.contains(&waited_in) {
            lines.push(waited_in);
        }
    }
    for (room, line) in lines {
        advance(ctx, &room, &line)?;
    }
    Ok(())
}

fn advance(ctx: &ExecCtx, room: &str, line: &str) -> Result<(), Error> {
    let key = (room.to_owned(), line.to_owned());
    loop {
        let Some((first, next)) = LINES.get(ctx, &key)? else {
            return Ok(());
        };
        if first == next {
            LINES.remove(ctx, &key);
            return Ok(());
        }
        let at = (key.0.clone(), key.1.clone(), first);
        let Some(mut head) = ARRIVING.get(ctx, &at)? else {
            LINES.put(ctx, &key, &(first + 1, next));
            continue;
        };
        match head.stage {
            Stage::Putting => return Ok(()),
            Stage::Fetching if !head.missing.is_empty() => return Ok(()),
            Stage::Fetching => {
                let puts = puttable(ctx, &head);
                if !puts.is_empty() {
                    let put = put(ctx, room, &head, &puts);
                    PUTTING.put(ctx, &put.seq, &at);
                    head.stage = Stage::Putting;
                    ARRIVING.put(ctx, &at, &head);
                    return Ok(());
                }
            }
            Stage::Ready => {}
        }
        let own = posted(&head.write).map(str::to_owned);
        let write = relocated(ctx, head.link, head.write)?;
        let ran = relay(ctx, room, &head.author, write, Answer::Wanted);
        if let Some(message) = ANSWERS.get(ctx, &at)? {
            RELAYED.put(ctx, &ran.seq, &message);
            ANSWERS.remove(ctx, &at);
        }
        ARRIVING.remove(ctx, &at);
        if let Some(own) = own {
            PLACED.remove(ctx, &(key.0.clone(), own));
        }
        LINES.put(ctx, &key, &(first + 1, next));
    }
}

fn file_name(file: &File) -> &str {
    file.path
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("file")
}

fn puttable(ctx: &QueryCtx, head: &Arriving) -> Vec<File> {
    let mut puts: Vec<File> = Vec::new();
    for file in &head.files {
        let identity = landed_key(head.link, file);
        let landed = LANDED.has(ctx, &identity);
        let lost = (file.chunks.iter()).any(|chunk| head.lost.contains(&chunk.sha256));
        let twice = (puts.iter()).any(|put| landed_key(head.link, put) == identity);
        let skipped = landed || lost || twice;
        if !skipped {
            puts.push(file.clone());
        }
    }
    puts
}

fn message_of(write: &Carried) -> &str {
    match write {
        Carried::Post { message_id, .. }
        | Carried::Notify { message_id, .. }
        | Carried::Sealed { message_id, .. }
        | Carried::Edit { message_id, .. }
        | Carried::Delete { message_id }
        | Carried::React { message_id, .. } => message_id,
    }
}

fn own_path(ctx: &QueryCtx, room: &str, message_id: &str, link: LinkId, file: &File) -> String {
    let identity = ctx.sha256(abi::encode(&landed_key(link, file)));
    let folder = abi::hex(&identity[..8]);
    let name = file_name(file);
    format!("/{}/{room}/{message_id}/{folder}/{name}", crate::FILES_ROOT)
}

fn put(ctx: &ExecCtx, room: &str, head: &Arriving, puts: &[File]) -> MessageId {
    let message_id = message_of(&head.write);
    let changes = (puts.iter())
        .map(|file| files_contract::Change::Put {
            path: own_path(ctx, room, message_id, head.link, file),
            exec: false,
            meta: BTreeMap::new(),
            content: files_contract::Content::Chunks {
                size: file.size,
                chunks: (file.chunks.iter())
                    .map(|chunk| BlobId::Sha256(chunk.sha256))
                    .collect(),
            },
        })
        .collect();
    let commit = files_contract::Op::Commit {
        base: None,
        message: format!("the files {message_id} attaches, from link {}", head.link),
        changes,
    };
    ctx.emit(files_contract::PROGRAM, &commit, Answer::Wanted)
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    if let Some(message) = RELAYED.get(ctx, &id.seq)? {
        RELAYED.remove(ctx, &id.seq);
        return settled(ctx, message, outcome);
    }
    let Some(at) = PUTTING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    PUTTING.remove(ctx, &id.seq);
    let (room, line, _) = at.clone();
    let Some(mut head) = ARRIVING.get(ctx, &at)? else {
        return advance(ctx, &room, &line);
    };
    if let Outcome::Applied { output } = outcome
        && let Ok(BlobId::Sha256(snapshot)) = abi::decode::<BlobId>(output)
    {
        let message_id = message_of(&head.write).to_owned();
        for file in puttable(ctx, &head) {
            let path = own_path(ctx, &room, &message_id, head.link, &file);
            LANDED.put(ctx, &landed_key(head.link, &file), &(path, snapshot));
        }
    }
    head.stage = Stage::Ready;
    ARRIVING.put(ctx, &at, &head);
    advance(ctx, &room, &line)
}

fn settled(ctx: &ExecCtx, message: u64, outcome: &Outcome) -> Result<(), Error> {
    let result = match outcome {
        Outcome::Applied { .. } => Ok(abi::encode(&messaging_protocol::Answer::Taken)),
        Outcome::Rejected(error) => Err(::program::kernel::refusal_from(error.clone())),
    };
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let settle = role::Op::Settle { message, result };
    ctx.emit(crosspond, &settle, Answer::Wanted);
    Ok(())
}

fn relocated(ctx: &QueryCtx, link: LinkId, write: Carried) -> Result<Carried, Error> {
    Ok(match write {
        Carried::Post {
            thread,
            message_id,
            blocks,
        } => Carried::Post {
            thread,
            message_id,
            blocks: moved(ctx, link, blocks)?,
        },
        Carried::Edit {
            message_id,
            blocks,
            base_rev,
        } => Carried::Edit {
            message_id,
            blocks: moved(ctx, link, blocks)?,
            base_rev,
        },
        other => other,
    })
}

fn moved(ctx: &QueryCtx, link: LinkId, blocks: Vec<Block>) -> Result<Vec<Block>, Error> {
    (blocks.into_iter())
        .map(|block| moved_block(ctx, link, block))
        .collect()
}

fn moved_block(ctx: &QueryCtx, link: LinkId, block: Block) -> Result<Block, Error> {
    Ok(match block {
        Block::Attachment(file) => {
            let there = (link, file.path.clone(), file.snapshot);
            match LANDED.get(ctx, &there)? {
                Some((path, snapshot)) => Block::Attachment(Attachment {
                    path,
                    snapshot,
                    ..file
                }),
                None => Block::Attachment(file),
            }
        }
        Block::Details { summary, blocks } => Block::Details {
            summary,
            blocks: moved(ctx, link, blocks)?,
        },
        other => other,
    })
}

pub(crate) fn relay(
    ctx: &ExecCtx,
    room: &str,
    author: &Principal,
    write: Carried,
    answer: Answer,
) -> MessageId {
    let op = conversations_contract::Op::Relay {
        resource: crate::discussed::resource(room),
        author: author.clone(),
        write,
    };
    crate::discussed::send_answered(ctx, &op, answer)
}
