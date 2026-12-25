//! The files a message attaches, held: each one's file object and chunks stay on a line of the
//! message's while it names them, read by blob after files lets its snapshot go and listed newest first.
//! A file put for the message itself leaves files once an edit or a delete names it no more.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, corrupt, unexpected_reply};
use abi::open::Open;
pub(crate) use conversations_contract::PUT_FOR;
use std::collections::BTreeSet;
use store::{PageRequest, PageResponse, Set};

use crate::message::Attachment;
use crate::reader::Reader;
use crate::state::{ATTACHED, RootKey, newest_first, seq_key};
use crate::{AttachedIn, Block, MsgRow};

pub const HOLDING: Set<(RootKey, u64)> = Set::new("holding/");

type Named = (String, [u8; 32]);

pub(crate) fn files(blocks: &[Block]) -> impl Iterator<Item = &Attachment> {
    crate::every_block(blocks).filter_map(|block| match block {
        Block::Attachment(file) => Some(file),
        _ => None,
    })
}

fn named(blocks: &[Block]) -> BTreeSet<Named> {
    files(blocks)
        .map(|file| (file.path.clone(), file.snapshot))
        .collect()
}

pub(crate) fn at(row: &MsgRow, file: &Attachment) -> (String, [u8; 32], RootKey, u64) {
    (
        file.path.clone(),
        file.snapshot,
        row.root_key.clone(),
        row.seq,
    )
}

fn line(root_key: &str, seq: u64, (path, snapshot): &Named) -> Vec<u8> {
    let mut line = b"a".to_vec();
    line.extend(abi::encode(&(
        root_key.to_owned(),
        seq,
        path.clone(),
        *snapshot,
    )));
    line
}

pub(crate) fn rewrite(ctx: &ExecCtx, before: Option<&[Block]>, row: &MsgRow) -> Result<(), Error> {
    let was = before.map(named).unwrap_or_default();
    let now = named(&row.blocks);
    for file in now.difference(&was) {
        hold(ctx, &row.root_key, row.seq, file)?;
    }
    for file in was.difference(&now) {
        ctx.blob_release_lines(line(&row.root_key, row.seq, file));
        let (path, snapshot) = file.clone();
        let at = (path, snapshot, row.root_key.clone(), row.seq);
        ATTACHED.remove(ctx, &at);
        crate::voices::VOICES.remove(ctx, &at);
    }
    match (was.is_empty(), now.is_empty()) {
        (true, false) => HOLDING.insert(ctx, &holding(&row.root_key, row.seq)),
        (false, true) => HOLDING.remove(ctx, &holding(&row.root_key, row.seq)),
        _ => {}
    }
    Ok(())
}

fn holding(root_key: &str, seq: u64) -> (RootKey, u64) {
    (seq_key(root_key), newest_first(seq))
}

pub(crate) fn fill(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = ATTACHED.batch(ctx, after.as_deref(), limit)?;
    for ((_, _, root_key, seq), _) in batch.rows {
        HOLDING.insert(ctx, &holding(&root_key, seq));
    }
    Ok(batch.next)
}

pub(crate) fn in_resource(
    ctx: &QueryCtx,
    reader: &Reader,
    resource: RootKey,
    page: &PageRequest,
) -> Result<PageResponse<Open<AttachedIn>>, Error> {
    let page = HOLDING.range_of(ctx, &resource, page)?;
    let seqs = (page.items.into_iter()).map(|(_, newest)| newest_first(newest));
    let at = seqs
        .map(|seq| Ok((crate::state::place_of(ctx, &resource, seq)?, seq)))
        .collect::<Result<Vec<_>, Error>>()?;
    let rows = crate::state::messages(ctx, at)?;
    let rows = crate::blocked::shown(ctx, reader, rows, |row| row)?;
    let mut items = Vec::new();
    for row in &rows {
        items.extend(held_by(ctx, row)?);
    }
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

fn held_by(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<Open<AttachedIn>>, Error> {
    let mut held = Vec::new();
    for file in files(&row.blocks) {
        if let Some(spans) = held_file(ctx, row, file)? {
            held.push(Open::from(AttachedIn {
                seq: row.seq,
                file: file.clone(),
                chunks: chunks(spans),
            }));
        }
    }
    Ok(held)
}

pub(crate) fn held_file(
    ctx: &QueryCtx,
    row: &MsgRow,
    file: &Attachment,
) -> Result<Option<files_contract::Spans>, Error> {
    let Some(object) = ATTACHED.get(ctx, &at(row, file))? else {
        return Ok(None);
    };
    let held = spans_of(ctx, object)?;
    Ok((!is_sealed(&held)).then_some(held))
}

fn is_sealed(held: &files_contract::Spans) -> bool {
    held.meta.contains_key(files_contract::sealed::WRAP)
}

fn hold(ctx: &ExecCtx, root_key: &str, seq: u64, file: &Named) -> Result<(), Error> {
    let Some(object) = file_object(ctx, file) else {
        return Ok(());
    };
    let held = spans_of(ctx, object)?;
    let (path, snapshot) = file.clone();
    let at = (path, snapshot, root_key.to_owned(), seq);
    if !is_sealed(&held) {
        crate::voices::keep(ctx, &at, &held);
    }
    ctx.blob_unread(files_contract::CHUNK);
    let line = line(root_key, seq, file);
    for id in std::iter::once(object).chain(chunks(held)) {
        let mut on = line.clone();
        on.extend_from_slice(id.digest());
        ctx.blob_hold_on(id, on)?;
    }
    ATTACHED.put(ctx, &at, &object);
    Ok(())
}

fn chunks(held: files_contract::Spans) -> Vec<BlobId> {
    held.spans.into_iter().map(|span| span.blob).collect()
}

fn spans_of(ctx: &QueryCtx, object: BlobId) -> Result<files_contract::Spans, Error> {
    let asked = files_contract::Query::Spans {
        file: object,
        offset: 0,
        len: u64::MAX,
    };
    match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Spans(Some(held)) => Ok(held),
        files_contract::Reply::Spans(None) => Err(corrupt(
            "file",
            object.digest(),
            "files names a file object the network does not hold",
        )),
        other => Err(unexpected_reply(files_contract::PROGRAM, "Spans", &other)),
    }
}

fn file_object(ctx: &QueryCtx, (path, snapshot): &Named) -> Option<BlobId> {
    let asked = files_contract::Query::Stat {
        path: path.clone(),
        at: Some(BlobId::Sha256(*snapshot)),
    };
    let answer =
        ctx.query::<files_contract::Query, files_contract::Reply>(files_contract::PROGRAM, &asked);
    let Ok(files_contract::Reply::Stat {
        entry: Some(entry), ..
    }) = answer
    else {
        return None;
    };
    match entry.node {
        files_contract::Node::File { file, .. } => Some(file),
        _ => None,
    }
}

pub(crate) fn unfile(ctx: &ExecCtx, before: &MsgRow, after: &MsgRow) -> Result<(), Error> {
    let own = &before.message_id;
    let kept: BTreeSet<String> = named(&after.blocks)
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    let mut head = None;
    let mut gone = BTreeSet::new();
    for file in named(&before.blocks) {
        if kept.contains(&file.0) {
            continue;
        }
        match its_own(ctx, before, &file) {
            Ok(Some(at)) => {
                head = Some(at);
                gone.insert(file.0);
            }
            Ok(None) => {}
            Err(refusal) => {
                crate::refused::unread(ctx, own, files_contract::PROGRAM, vec![file.0], &refusal)?;
            }
        }
    }
    let Some(head) = head else {
        return Ok(());
    };
    let changes = (gone.iter())
        .map(|path| files_contract::Change::Remove { path: path.clone() })
        .collect();
    let commit = files_contract::Op::Commit {
        base: Some(head),
        message: format!("message {own} names these files no more"),
        changes,
    };
    let gone = gone.into_iter().collect();
    crate::refused::ask(ctx, own, files_contract::PROGRAM, gone, &commit)
}

fn its_own(ctx: &QueryCtx, row: &MsgRow, file: &Named) -> Result<Option<BlobId>, Error> {
    let (path, attached_at) = file.clone();
    let asked = files_contract::Query::Stat {
        path: path.clone(),
        at: None,
    };
    let (snapshot, entry) = match ctx
        .query::<files_contract::Query, files_contract::Reply>(files_contract::PROGRAM, &asked)?
    {
        files_contract::Reply::Stat { snapshot, entry } => (snapshot, entry),
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
    };
    let Some(entry) = entry.filter(|entry| entry.meta.get(PUT_FOR) == Some(&row.message_id)) else {
        return Ok(None);
    };
    let held = ATTACHED.get(ctx, &(path, attached_at, row.root_key.clone(), row.seq))?;
    let unchanged = match (held, entry.node) {
        (Some(held), files_contract::Node::File { file, .. }) => held == file,
        (None, files_contract::Node::File { .. }) => true,
        _ => false,
    };
    Ok(snapshot.filter(|_| unchanged))
}

pub(crate) fn held(
    ctx: &QueryCtx,
    path: String,
    snapshot: [u8; 32],
) -> Result<Option<BlobId>, Error> {
    let first = ATTACHED.prefix_of(&(path, snapshot)).limit(1);
    let rows = ATTACHED.scan(ctx, first)?;
    Ok(rows.into_iter().next().map(|(_, object)| object))
}
