//! Reader-scoped labels for links to conversations and their messages, each path read as a
//! conversation's link (`link::of`) whose seq names a message of its resource at any part; a
//! message reads the same from any program's link (`message_label`, `message_preview`).
use crate::reader::Reader;
use crate::{Address, MsgRow, Principal, Resource};
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};

fn parse(ctx: &QueryCtx, path: &[String]) -> Result<Option<(Address, Option<u64>)>, Error> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let Some((mut at, seq)) = crate::link::of(&path) else {
        return Ok(None);
    };
    crate::names::Names::stored(ctx).address(&mut at)?;
    Ok(Some((at, seq)))
}

fn named(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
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
    Ok(row.filter(|row| !row.deleted))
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
    Ok(Some(message_label(ctx, &named(ctx, &at)?, &row)?))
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
    Ok(Some(message_preview(ctx, &named(ctx, &at)?, &row, lines)?))
}

pub fn message_label(ctx: &QueryCtx, place: &str, row: &MsgRow) -> Result<String, Error> {
    let author = author_name(ctx, &row.author)?;
    Ok(format!("{place} · {author}: {}", first_line(row)))
}

pub fn message_preview(
    ctx: &QueryCtx,
    place: &str,
    row: &MsgRow,
    lines: u64,
) -> Result<Preview, Error> {
    let author = author_name(ctx, &row.author)?;
    let blocks: Vec<String> = row
        .blocks
        .iter()
        .map(|block| crate::plain_text(std::slice::from_ref(block)))
        .collect();
    let words = first_lines(&blocks.join("\n"), lines).join("\n");
    Ok(Preview {
        title: format!("{place} · {author}"),
        caption: format!("Message {}", row.seq),
        body: PreviewBody::Words(words),
    })
}

pub(crate) fn first_line(row: &MsgRow) -> String {
    let body = crate::plain_text(
        row.blocks
            .first()
            .map(std::slice::from_ref)
            .unwrap_or_default(),
    );
    body.lines().next().unwrap_or_default().to_owned()
}

pub(crate) fn author_name(ctx: &QueryCtx, author: &Principal) -> Result<String, Error> {
    let mut profiles = Vec::new();
    if let Some(number) = author.account() {
        let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
        if let identity_contract::Reply::Profile(Some(profile)) = ctx
            .query::<identity_contract::Query, identity_contract::Reply>(
                &identity,
                &identity_contract::Query::Profile { number },
            )?
        {
            profiles.push(profile);
        }
    }
    Ok(crate::view::Names::from_roster(profiles)
        .author(author)
        .to_string())
}
