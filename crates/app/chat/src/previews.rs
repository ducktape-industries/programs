//! Reader-scoped labels for links to chat messages.
use crate::reader::Reader;
use crate::{MsgRow, Principal};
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

fn label(ctx: &QueryCtx, reader: &Reader, path: &[String]) -> Result<Option<String>, Error> {
    let [room, seq] = path else { return Ok(None) };
    let Ok(seq) = seq.parse::<u64>() else {
        return Ok(None);
    };
    if !reader.may_read(ctx, room)? {
        return Ok(None);
    }
    let Some(row) = crate::state::stored(ctx, &(room.clone(), seq))? else {
        return Ok(None);
    };
    let row = row.row();
    if row.deleted {
        return Ok(None);
    }
    let Some(info) = crate::queries::channel(ctx, room)? else {
        return Ok(None);
    };
    let first = first_line(&row);
    let author = author_name(ctx, &row.author)?;
    Ok(Some(format!("#{} · {author}: {first}", info.channel.name)))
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
        if let abi::role::identity::Reply::Profile(Some(profile)) = ctx
            .query::<abi::role::identity::Query, abi::role::identity::Reply>(
                &identity,
                &abi::role::identity::Query::Profile(number),
            )?
        {
            profiles.push(profile);
        }
    }
    Ok(crate::view::Names::from_roster(profiles)
        .author(author)
        .to_string())
}
