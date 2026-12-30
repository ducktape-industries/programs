//! Writes from another network that attach files: each waits for its files, holding what is here of
//! them, and for a message it names that waits here, then lands naming copies chat put in files for
//! its message alone and takes out once it names them no more; a file not fetched stays as named.
use std::collections::BTreeMap;

use ::program::{
    Cause, Error, ExecCtx, MessageId, Outcome, Principal, QueryCtx, Reply as Answer, unauthorized,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::Carried;
use crosspond_trait::{Carrying, Wanted};
use messaging_protocol::File;
use messaging_trait::message::{Attachment, every_block};
use messaging_trait::{Block, Brought, Said};
use protocol::Protocol as _;
use store::{Map, Set};
use written_trait::Did;

use crate::{BlobId, LinkId, Op};

type Room = String;
type Line = String;
type Fetch = (LinkId, [u8; 32]);
type Source = (LinkId, String, [u8; 32]);
type Place = (Room, Line, u64);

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

/// The file chat put here for one message in place of the one its writer's network named.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkedCopy {
    pub(crate) path: String,
    pub(crate) snapshot: [u8; 32],
    /// Whether the message named it when it was last written, so far as chat could read the write.
    pub(crate) named: bool,
}

pub(crate) const LINES: Map<(Room, Line), (u64, u64)> = Map::new("arriving-line/");
pub(crate) const ARRIVING: Map<(Room, Line, u64), Arriving> = Map::new("arriving/");
pub(crate) const PLACED: Map<(Room, String), Line> = Map::new("arriving-placed/");
pub(crate) const WAITING: Set<(Fetch, Room, Line, u64)> = Set::new("arriving-wait/");
pub(crate) const PUTTING: Map<u64, Place> = Map::new("arriving-put/");
pub(crate) const LANDING: Map<u64, Place> = Map::new("arriving-landing/");
pub(crate) const COPIES: Map<(String, Source), LinkedCopy> = Map::new("arriving-copy/");
pub(crate) const COPIES_ALL_SHARED: Map<Source, (String, [u8; 32])> = Map::new("arriving-landed/");
pub(crate) const ANSWERS: Map<Place, u64> = Map::new("arriving-answers/");
pub(crate) const LAST: Map<(Room, String), u64> = Map::new("arriving-last/");

fn source(link: LinkId, file: &File) -> Source {
    (link, file.path.clone(), file.snapshot)
}

fn copy_of(message_id: &str, link: LinkId, file: &File) -> (String, Source) {
    (message_id.to_owned(), source(link, file))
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
    let named_waits_in = match named {
        Some(named) => line_about(ctx, room, named)?,
        None => None,
    };
    Ok(named_waits_in.unwrap_or_else(|| own.clone()))
}

fn line_about(ctx: &QueryCtx, room: &str, message_id: &str) -> Result<Option<Line>, Error> {
    let message = (room.to_owned(), message_id.to_owned());
    if let Some(line) = PLACED.get(ctx, &message)? {
        return Ok(Some(line));
    }
    let its_own = LINES.has(ctx, &message);
    Ok(its_own.then_some(message.1))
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
    let message_id = message_of(&write).to_owned();
    let all_put = (files.iter()).all(|file| COPIES.has(ctx, &copy_of(&message_id, link, file)));
    let lands_now = line_is_empty && all_put;
    if lands_now {
        let write = relocated(ctx, link, write)?;
        return relay(ctx, &room, author, write, Answer::None).map(drop);
    }
    let at = (room.clone(), line.clone(), next);
    let mut missing = Vec::new();
    for file in &files {
        if COPIES.has(ctx, &copy_of(&message_id, link, file)) {
            continue;
        }
        for chunk in &file.chunks {
            let held = ctx
                .blob_stat(BlobId::Sha256(chunk.sha256))
                .is_some_and(|header| header.len == chunk.len);
            if held {
                hold(ctx, &at, chunk.sha256)?;
                continue;
            }
            if missing.contains(&chunk.sha256) {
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
    ARRIVING.put(ctx, &at, &arriving);
    if let Some(message) = packet_run_here(ctx) {
        ANSWERS.put(ctx, &at, &message);
        crosspond_trait::answer_later(ctx, message)?;
    }
    LAST.put(ctx, &(room.clone(), message_id), &next);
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
    let wanted = Wanted {
        link,
        role: messaging_protocol::Op::ROLE.to_owned(),
        blob: BlobId::Sha256(sha256),
        len,
        told: Some(fetched_told(link)),
    };
    crosspond_trait::request(ctx, wanted)
}

fn fetched_told(link: LinkId) -> Vec<u8> {
    crosspond_trait::told(|carried| Op::Fetched {
        link,
        request: carried.request.number(),
        blob: carried.blob,
        state: carried.state,
    })
}

pub(crate) fn fetched(
    ctx: &ExecCtx,
    link: LinkId,
    blob: BlobId,
    state: Carrying,
) -> Result<(), Error> {
    if crate::linked::by_crosspond(ctx).is_none() {
        return Err(unauthorized(
            "only crosspond tells chat what became of a chunk it fetches",
        ));
    }
    let BlobId::Sha256(sha256) = blob else {
        return Ok(());
    };
    let received = state == Carrying::Received;
    let mut lines: Vec<(Room, Line)> = Vec::new();
    let waiters = WAITING.scan(ctx, WAITING.prefix_of(&(link, sha256)))?;
    for (asked, room, line, seq) in waiters {
        WAITING.remove(ctx, &(asked, room.clone(), line.clone(), seq));
        let at = (room.clone(), line.clone(), seq);
        if let Some(mut arriving) = ARRIVING.get(ctx, &at)? {
            arriving.missing.retain(|chunk| *chunk != sha256);
            if received {
                hold(ctx, &at, sha256)?;
            } else {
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

fn hold(ctx: &ExecCtx, at: &Place, chunk: [u8; 32]) -> Result<(), Error> {
    ctx.blob_unread(files_trait::BLOB_KIND);
    let line = [ARRIVING.key(at), chunk.to_vec()].concat();
    ctx.blob_hold_on(BlobId::Sha256(chunk), line)
}

fn advance(ctx: &ExecCtx, room: &str, line: &str) -> Result<(), Error> {
    let key = (room.to_owned(), line.to_owned());
    loop {
        let Some((first, next)) = LINES.get(ctx, &key)? else {
            return Ok(());
        };
        if first == next {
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
                    let put = put(ctx, room, &head, &puts)?;
                    PUTTING.put(ctx, &put.seq, &at);
                    head.stage = Stage::Putting;
                    ARRIVING.put(ctx, &at, &head);
                    return Ok(());
                }
            }
            Stage::Ready => {}
        }
        head.stage = Stage::Ready;
        ARRIVING.put(ctx, &at, &head);
        let write = relocated(ctx, head.link, head.write)?;
        let ran = relay(ctx, room, &head.author, write, Answer::Wanted)?;
        LANDING.put(ctx, &ran.seq, &at);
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
    let message_id = message_of(&head.write);
    let mut puts: Vec<File> = Vec::new();
    for file in &head.files {
        let already_put = COPIES.has(ctx, &copy_of(message_id, head.link, file));
        let lost = (file.chunks.iter()).any(|chunk| head.lost.contains(&chunk.sha256));
        let twice = (puts.iter()).any(|put| source(head.link, put) == source(head.link, file));
        let skipped = already_put || lost || twice;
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
    let identity = ctx.sha256(abi::encode(&source(link, file)));
    let folder = abi::hex(&identity[..8]);
    let name = file_name(file);
    format!("/{}/{room}/{message_id}/{folder}/{name}", crate::FILES_ROOT)
}

fn put(ctx: &ExecCtx, room: &str, head: &Arriving, puts: &[File]) -> Result<MessageId, Error> {
    let message_id = message_of(&head.write);
    let changes = (puts.iter())
        .map(|file| files_trait::Change::Put {
            path: own_path(ctx, room, message_id, head.link, file),
            exec: false,
            meta: BTreeMap::new(),
            size: file.size,
            blobs: (file.chunks.iter())
                .map(|chunk| BlobId::Sha256(chunk.sha256))
                .collect(),
        })
        .collect();
    let commit = files_trait::Commit {
        base: None,
        message: format!("the files {message_id} attaches, from link {}", head.link),
        changes,
    };
    files_trait::try_commit(ctx, commit)
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    if let Some(at) = PUTTING.get(ctx, &id.seq)? {
        PUTTING.remove(ctx, &id.seq);
        return put_or_refused(ctx, at, outcome);
    }
    if let Some(at) = LANDING.get(ctx, &id.seq)? {
        LANDING.remove(ctx, &id.seq);
        return landed_or_refused(ctx, at, outcome);
    }
    Ok(())
}

fn put_or_refused(ctx: &ExecCtx, at: Place, outcome: &Outcome) -> Result<(), Error> {
    let (room, line, _) = at.clone();
    let Some(mut head) = ARRIVING.get(ctx, &at)? else {
        return advance(ctx, &room, &line);
    };
    if let Outcome::Applied { output } = outcome
        && let Ok(BlobId::Sha256(snapshot)) = abi::decode::<BlobId>(output)
    {
        let message_id = message_of(&head.write);
        for file in puttable(ctx, &head) {
            let copy = LinkedCopy {
                path: own_path(ctx, &room, message_id, head.link, &file),
                snapshot,
                named: false,
            };
            COPIES.put(ctx, &copy_of(message_id, head.link, &file), &copy);
        }
    }
    head.stage = Stage::Ready;
    ARRIVING.put(ctx, &at, &head);
    advance(ctx, &room, &line)
}

fn landed_or_refused(ctx: &ExecCtx, at: Place, outcome: &Outcome) -> Result<(), Error> {
    if let Some(message) = ANSWERS.get(ctx, &at)? {
        ANSWERS.remove(ctx, &at);
        settled(ctx, message, outcome)?;
    }
    let Some(arrived) = ARRIVING.get(ctx, &at)? else {
        return Ok(());
    };
    ARRIVING.remove(ctx, &at);
    ctx.blob_release_lines(ARRIVING.key(&at));
    let (room, line, seq) = at;
    let message_id = message_of(&arrived.write);
    take_out_unnamed(ctx, &room, message_id)?;
    let message = (room.clone(), message_id.to_owned());
    if LAST.get(ctx, &message)?.is_none_or(|last| last == seq) {
        LAST.remove(ctx, &message);
        PLACED.remove(ctx, &message);
    }
    let key = (room, line);
    if LINES.get(ctx, &key)? == Some((seq + 1, seq + 1)) {
        LINES.remove(ctx, &key);
    }
    Ok(())
}

pub(crate) fn written(
    ctx: &ExecCtx,
    room: &str,
    message_id: &str,
    did: Option<&Did>,
) -> Result<(), Error> {
    let copies = COPIES.scan(ctx, COPIES.prefix_of(&message_id.to_owned()))?;
    if copies.is_empty() {
        return Ok(());
    }
    let blocks = match did {
        Some(Did::Posted { blocks, .. } | Did::Edited { blocks }) => blocks.read(),
        Some(Did::Deleted) => Some(Vec::new()),
        Some(Did::Reacted { .. }) => return Ok(()),
        None => None,
    };
    for (key, copy) in copies {
        let named = (blocks.as_ref()).is_none_or(|blocks| names(blocks, &copy.path));
        COPIES.put(ctx, &key, &LinkedCopy { named, ..copy });
    }
    take_out_unnamed(ctx, room, message_id)
}

fn names(blocks: &[Block], path: &str) -> bool {
    every_block(blocks).any(|block| match block {
        Block::Attachment(file) => file.path == path,
        _ => false,
    })
}

fn take_out_unnamed(ctx: &ExecCtx, room: &str, message_id: &str) -> Result<(), Error> {
    let mut unnamed = COPIES.scan(ctx, COPIES.prefix_of(&message_id.to_owned()))?;
    unnamed.retain(|(_, copy)| !copy.named);
    if unnamed.is_empty() {
        return Ok(());
    }
    let still_to_name = still_to_name(ctx, room, message_id)?;
    for (key, copy) in unnamed {
        if still_to_name.contains(&key.1) {
            continue;
        }
        COPIES.remove(ctx, &key);
        let as_chat_put_it = Some(files_trait::Snapshot::named(BlobId::Sha256(copy.snapshot)));
        let commit = files_trait::Commit {
            base: as_chat_put_it,
            message: format!("{message_id} attaches this file no more"),
            changes: vec![files_trait::Change::Remove { path: copy.path }],
        };
        files_trait::try_commit(ctx, commit)?;
    }
    Ok(())
}

fn still_to_name(ctx: &QueryCtx, room: &str, message_id: &str) -> Result<Vec<Source>, Error> {
    let Some(line) = line_about(ctx, room, message_id)? else {
        return Ok(Vec::new());
    };
    let in_line = ARRIVING.prefix_of(&(room.to_owned(), line));
    let waiting = ARRIVING.scan(ctx, in_line)?;
    Ok((waiting.iter())
        .filter(|(_, arriving)| message_of(&arriving.write) == message_id)
        .flat_map(|(_, arriving)| (arriving.files.iter()).map(|file| source(arriving.link, file)))
        .collect())
}

pub(crate) fn give_each_message_its_copies(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = COPIES_ALL_SHARED.batch(ctx, after.as_deref(), limit)?;
    for (source, (path, snapshot)) in page.rows {
        COPIES_ALL_SHARED.remove(ctx, &source);
        let Some((room, message_id)) = put_for(&path) else {
            continue;
        };
        let named = match messaging_trait::message(ctx, message_id.to_owned(), None) {
            Ok(Some(message)) => names(&message.blocks, &path),
            _ => true,
        };
        let copy = LinkedCopy {
            path: path.clone(),
            snapshot,
            named,
        };
        COPIES.put(ctx, &(message_id.to_owned(), source), &copy);
        take_out_unnamed(ctx, room, message_id)?;
    }
    Ok(page.next)
}

fn put_for(path: &str) -> Option<(&str, &str)> {
    let beneath = path.strip_prefix(&format!("/{}/", crate::FILES_ROOT))?;
    let (room, beneath) = beneath.split_once('/')?;
    let (folder, _name) = beneath.rsplit_once('/')?;
    let (message_id, _identity) = folder.rsplit_once('/')?;
    Some((room, message_id))
}

fn settled(ctx: &ExecCtx, message: u64, outcome: &Outcome) -> Result<(), Error> {
    let result = match outcome {
        Outcome::Applied { .. } => Ok(abi::encode(&messaging_protocol::Answer::Taken)),
        Outcome::Rejected(error) => Err(::program::kernel::refusal_from(error.clone())),
    };
    crosspond_trait::answer_now(ctx, message, result)
}

fn relocated(ctx: &QueryCtx, link: LinkId, write: Carried) -> Result<Carried, Error> {
    Ok(match write {
        Carried::Post {
            thread,
            message_id,
            blocks,
        } => Carried::Post {
            blocks: moved(ctx, link, &message_id, blocks)?,
            thread,
            message_id,
        },
        Carried::Edit {
            message_id,
            blocks,
            base_rev,
        } => Carried::Edit {
            blocks: moved(ctx, link, &message_id, blocks)?,
            message_id,
            base_rev,
        },
        other => other,
    })
}

fn moved(
    ctx: &QueryCtx,
    link: LinkId,
    message_id: &str,
    blocks: Vec<Block>,
) -> Result<Vec<Block>, Error> {
    (blocks.into_iter())
        .map(|block| moved_block(ctx, link, message_id, block))
        .collect()
}

fn moved_block(
    ctx: &QueryCtx,
    link: LinkId,
    message_id: &str,
    block: Block,
) -> Result<Block, Error> {
    Ok(match block {
        Block::Attachment(file) => {
            let there = (link, file.path.clone(), file.snapshot);
            match COPIES.get(ctx, &(message_id.to_owned(), there))? {
                Some(copy) => Block::Attachment(Attachment {
                    path: copy.path,
                    snapshot: copy.snapshot,
                    ..file
                }),
                None => Block::Attachment(file),
            }
        }
        Block::Details { summary, blocks } => Block::Details {
            summary,
            blocks: moved(ctx, link, message_id, blocks)?,
        },
        other => other,
    })
}

fn relay(
    ctx: &ExecCtx,
    room: &str,
    author: &Principal,
    write: Carried,
    answer: Answer,
) -> Result<MessageId, Error> {
    let brought = match write {
        Carried::Post {
            thread,
            message_id,
            blocks,
        } => Brought::Post {
            thread,
            message_id,
            said: Said::Blocks(blocks),
        },
        Carried::Notify {
            thread,
            message_id,
            notice,
            text,
        } => Brought::Post {
            thread,
            message_id,
            said: Said::Notice {
                notice,
                text,
                by: None,
            },
        },
        Carried::Edit {
            message_id, blocks, ..
        } => Brought::Edit { message_id, blocks },
        Carried::Delete { message_id } => Brought::Delete { message_id },
        Carried::React {
            message_id,
            emoji,
            on,
        } => Brought::React {
            message_id,
            emoji,
            on,
        },
        sealed @ Carried::Sealed { .. } => {
            return crate::sealing::relay(ctx, room, author, sealed, answer);
        }
    };
    let room = crate::discussed::resource(room);
    match answer {
        Answer::None => messaging_trait::bring(ctx, room, author.clone(), brought),
        Answer::Wanted => messaging_trait::try_bring(ctx, room, author.clone(), brought),
    }
}
