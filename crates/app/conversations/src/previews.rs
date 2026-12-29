//! Reader-scoped labels for links to conversations and their messages, each path read as a
//! conversation's link (`link::of`) whose seq names a message of its resource at any part; a
//! message reads the same from any program's link (`message_label`, `message_preview`).
use crate::reader::Reader;
use crate::{Address, MsgRow, Resource};
pub(crate) use conversations_contract::{author_name, first_line, message_label, message_preview};

use ::program::preview::{Preview, PreviewBody};

use ::program::{Error, QueryCtx};

fn parse(ctx: &QueryCtx, path: &[String]) -> Result<Option<(Address, Option<u64>)>, Error> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let Some((mut at, seq)) = crate::link::of(&path) else {
        return Ok(None);
    };
    crate::names::Names::stored(ctx).address(&mut at)?;
    Ok(Some((at, seq)))
}

pub(crate) fn named(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
    Ok(match crate::opened::place_label(ctx, at)? {
        Some(label) => label.title,
        None => format!("{} {}", at.resource.kind, at.resource.id),
    })
}

fn readable_row(
    ctx: &QueryCtx,
    reader: &Reader,
    resource: &Resource,
    seq: u64,
) -> Result<Option<MsgRow>, Error> {
    let root_key = resource.key();
    if !reader.may_read(ctx, &root_key)? {
        return Ok(None);
    }
    let row = crate::state::stored(ctx, &(root_key, seq))?.map(|row| row.row());
    crate::blocked::shown_row(ctx, reader, row.filter(|row| !row.deleted))?
        .map(|row| crate::voices::in_its_words(ctx, row))
        .transpose()
}

pub(crate) fn label(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
) -> Result<Option<String>, Error> {
    let Some((at, Some(seq))) = parse(ctx, path)? else {
        return Ok(None);
    };
    let Some(row) = readable_row(ctx, reader, &at.resource, seq)? else {
        return Ok(None);
    };
    Ok(Some(message_label(
        ctx,
        &named(ctx, &at)?,
        &row.author,
        &row.blocks,
    )?))
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some((at, seq)) = parse(ctx, path)? else {
        return Ok(None);
    };
    let Some(seq) = seq else {
        if !reader.may_read(ctx, &at.resource.key())? {
            return Ok(None);
        }
        return Ok(Some(Preview {
            title: named(ctx, &at)?,
            caption: "Conversation".into(),
            body: PreviewBody::Nothing,
        }));
    };
    let Some(row) = readable_row(ctx, reader, &at.resource, seq)? else {
        return Ok(None);
    };
    Ok(Some(message_preview(
        ctx,
        &named(ctx, &at)?,
        (row.seq, &row.author, &row.blocks),
        lines,
    )?))
}
