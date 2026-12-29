//! Reader-scoped labels and previews for chat's links: `[room]` names the room, `[room, seq]` a
//! message in it, read as the reader and worded as it is wherever it is linked.
use ::program::preview::{Preview, PreviewBody};
use ::program::{Error, QueryCtx};
use messaging_trait::{Message, message_label, message_preview};

use crate::reader::Reader;

pub(crate) fn label(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
) -> Result<Option<String>, Error> {
    let Some(linked) = crate::discussed::link(path) else {
        return Ok(None);
    };
    let Some(room) = room_title(ctx, reader, &linked.id)? else {
        return Ok(None);
    };
    let Some(seq) = linked.seq else {
        return Ok(Some(room));
    };
    match message(ctx, reader, &linked.id, seq)? {
        Some(said) => message_label(ctx, &room, &said.author, &said.blocks).map(Some),
        None => Ok(None),
    }
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some(linked) = crate::discussed::link(path) else {
        return Ok(None);
    };
    let Some(room) = room_title(ctx, reader, &linked.id)? else {
        return Ok(None);
    };
    let Some(seq) = linked.seq else {
        return Ok(Some(Preview {
            title: room,
            caption: "Chat room".into(),
            body: PreviewBody::Nothing,
        }));
    };
    match message(ctx, reader, &linked.id, seq)? {
        Some(said) => {
            let message = (said.seq, &said.author, said.blocks.as_slice());
            message_preview(ctx, &room, message, lines).map(Some)
        }
        None => Ok(None),
    }
}

pub(crate) fn room_title(
    ctx: &QueryCtx,
    reader: &Reader,
    room: &str,
) -> Result<Option<String>, Error> {
    if !reader.may_read(ctx, room)? {
        return Ok(None);
    }
    let Some(info) = crate::queries::channel(ctx, &room.to_owned())? else {
        return Ok(None);
    };
    let room = info.channel;
    if !crate::is_direct(&room.id) {
        return Ok(Some(format!("#{}", room.name)));
    }
    let reading = reader.account(ctx)?.and_then(|reader| reader.account());
    crate::discussed::called(ctx, &room, reading).map(Some)
}

fn message(
    ctx: &QueryCtx,
    reader: &Reader,
    room: &str,
    seq: u64,
) -> Result<Option<Message>, Error> {
    let source = crate::discussed::resource(room);
    let reader = reader.account(ctx)?.and_then(|reader| reader.account());
    messaging_trait::at(ctx, source, seq, reader)
}
