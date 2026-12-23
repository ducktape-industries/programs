//! The files a message attaches, held: each one's file object and chunks stay on a line of the
//! message's while it names them, so an attachment reads by blob after files lets its snapshot go.
//! A file put for the message itself leaves files once an edit or a delete names it no more.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, corrupt, unexpected_reply};
pub(crate) use conversations_contract::PUT_FOR;
use std::collections::BTreeSet;

use crate::state::ATTACHED;
use crate::{Block, MsgRow};

type Named = (String, [u8; 32]);

fn named(blocks: &[Block]) -> BTreeSet<Named> {
    crate::every_block(blocks)
        .filter_map(|block| match block {
            Block::Attachment(file) => Some((file.path.clone(), file.snapshot)),
            _ => None,
        })
        .collect()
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
        ATTACHED.remove(ctx, &(path, snapshot, row.root_key.clone(), row.seq));
    }
    Ok(())
}

fn hold(ctx: &ExecCtx, root_key: &str, seq: u64, file: &Named) -> Result<(), Error> {
    let Some(object) = file_object(ctx, file) else {
        return Ok(());
    };
    let asked = files_contract::Query::Spans {
        file: object,
        offset: 0,
        len: u64::MAX,
    };
    let held = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Spans(Some(held)) => held.spans,
        files_contract::Reply::Spans(None) => {
            return Err(corrupt(
                "file",
                object.digest(),
                "files names a file object the network does not hold",
            ));
        }
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Spans", &other)),
    };
    let line = line(root_key, seq, file);
    for id in std::iter::once(object).chain(held.iter().map(|span| span.blob)) {
        let mut on = line.clone();
        on.extend_from_slice(id.digest());
        ctx.blob_hold_on(id, on)?;
    }
    let (path, snapshot) = file.clone();
    ATTACHED.put(ctx, &(path, snapshot, root_key.to_owned(), seq), &object);
    Ok(())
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
