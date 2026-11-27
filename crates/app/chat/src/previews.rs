//! Reader-scoped labels and previews for links to chat rooms; a link to a message in one is
//! conversations' to answer.
use crate::reader::Reader;
use ::program::preview::{Preview, PreviewBody};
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
        let label = preview(ctx, reader, &path, 0)?.map(|preview| preview.title);
        Ok((path, label))
    })
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
    _lines: u64,
) -> Result<Option<Preview>, Error> {
    let [room] = path else {
        return Ok(None);
    };
    if !reader.may_read(ctx, room)? {
        return Ok(None);
    }
    let Some(info) = crate::queries::channel(ctx, room)? else {
        return Ok(None);
    };
    Ok(Some(Preview {
        title: format!("#{}", info.channel.name),
        caption: "Chat room".into(),
        body: PreviewBody::Nothing,
    }))
}
