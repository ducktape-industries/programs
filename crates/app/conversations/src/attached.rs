//! The files a message attaches, held: each one's file object and chunks stay on a line of the
//! message's while it names them, so an attachment reads by blob after files lets its snapshot go.
use std::collections::BTreeSet;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, corrupt, unexpected_reply};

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

pub(crate) fn held(
    ctx: &QueryCtx,
    path: String,
    snapshot: [u8; 32],
) -> Result<Option<BlobId>, Error> {
    let first = ATTACHED.prefix_of(&(path, snapshot)).limit(1);
    let rows = ATTACHED.scan(ctx, first)?;
    Ok(rows.into_iter().next().map(|(_, object)| object))
}
