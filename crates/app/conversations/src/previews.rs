//! Reader-scoped labels for links to conversations and their messages: a path is a resource's
//! program, kind and id, each one segment, and a message's seq after them.
use crate::reader::Reader;
use crate::{MsgRow, Principal, Resource};
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};
use store::{PageRequest, PageResponse};

type Labels = PageResponse<(Vec<String>, Option<String>)>;

pub(crate) fn read(
    ctx: &QueryCtx,
    reader: &Reader,
    mut paths: Vec<Vec<String>>,
    page: &PageRequest,
) -> Result<Labels, Error> {
    paths.sort();
    paths.dedup();
    let page = PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = abi::encode(&("link-previews", &paths));
    page.listing(ctx, scope)?.slice(&paths)?.try_map(|path| {
        let label = label(ctx, reader, &path)?;
        Ok((path, label))
    })
}

fn parse(path: &[String]) -> Option<(Resource, Option<u64>)> {
    match path {
        [program, kind, id] => Some((Resource::new(program, kind, id), None)),
        [program, kind, id, seq] => {
            let seq = seq.parse::<u64>().ok()?;
            Some((Resource::new(program, kind, id), Some(seq)))
        }
        _ => None,
    }
    .filter(|(resource, _)| resource.check().is_ok())
}

fn named(resource: &Resource) -> String {
    format!("{} {}", resource.kind, resource.id)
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

fn label(ctx: &QueryCtx, reader: &Reader, path: &[String]) -> Result<Option<String>, Error> {
    let Some((resource, Some(seq))) = parse(path) else {
        return Ok(None);
    };
    let Some(row) = readable_row(ctx, reader, &resource, seq)? else {
        return Ok(None);
    };
    let author = author_name(ctx, &row.author)?;
    Ok(Some(format!(
        "{} · {author}: {}",
        named(&resource),
        first_line(&row)
    )))
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some((resource, seq)) = parse(path) else {
        return Ok(None);
    };
    let Some(seq) = seq else {
        if !reader.may_read(ctx, &resource.key())? {
            return Ok(None);
        }
        return Ok(Some(Preview {
            title: named(&resource),
            caption: "Conversation".into(),
            body: PreviewBody::Nothing,
        }));
    };
    let Some(row) = readable_row(ctx, reader, &resource, seq)? else {
        return Ok(None);
    };
    let author = author_name(ctx, &row.author)?;
    let blocks: Vec<String> = row
        .blocks
        .iter()
        .map(|block| crate::plain_text(std::slice::from_ref(block)))
        .collect();
    let words = first_lines(&blocks.join("\n"), lines).join("\n");
    Ok(Some(Preview {
        title: format!("{} · {author}", named(&resource)),
        caption: format!("Message {seq}"),
        body: PreviewBody::Words(words),
    }))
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
