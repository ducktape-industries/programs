//! Reader-scoped labels and previews for links to chat rooms; a link to a message in one is
//! conversations' to answer.
use crate::reader::Reader;
use ::program::preview::{Preview, PreviewBody};
use ::program::{Error, QueryCtx};

pub(crate) fn label(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
) -> Result<Option<String>, Error> {
    Ok(preview(ctx, reader, path, 0)?.map(|preview| preview.title))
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
