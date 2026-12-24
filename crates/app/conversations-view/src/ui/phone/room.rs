//! The open conversation on a phone: its notices, the timeline, what is under way where words take
//! the whole width, and the composer band, under its title when the view has a pane of its own and
//! bare when a frame embeds it.
use view::prelude::*;

use super::{composer, parts, timeline};
use crate::composer::Target;
use crate::{Conversation, Pane, Room};
use view::design::Ladder;

pub(super) fn screen(
    chat: &Conversation,
    room: &Room,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if chat.inline_post().is_some() {
        return div()
            .id("chat-room-post")
            .w_full()
            .flex()
            .flex_col()
            .child(timeline::list(Pane::Timeline, cx, theme, ladder))
            .into_any_element();
    }
    if let Some(root) = chat.alone() {
        let alone = crate::ui::below::alone(chat, room, root, true, cx, theme, ladder);
        return div()
            .id("chat-thread-alone")
            .map(|thread| chat.frame_box(thread))
            .flex()
            .flex_col()
            .children(alone)
            .into_any_element();
    }
    let post = Target::Post {
        channel: room.id.clone(),
        thread: None,
    };
    let hint = chat.composer_hint(room);
    let band = composer::band(chat, Pane::Timeline, post, &hint, cx, theme, ladder);
    let under_way = crate::ui::strip::strip(chat, Pane::Timeline, cx, theme, ladder);
    let place = div()
        .id("chat-room-place")
        .map(|room| chat.frame_box(room))
        .flex()
        .flex_col()
        .children(parts::names_notice(chat, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(parts::confirmation(chat, cx, theme, ladder))
        .child(timeline::list(Pane::Timeline, cx, theme, ladder))
        .children(under_way)
        .child(band)
        .into_any_element();
    if chat.framed {
        return place;
    }
    design::page(
        "chat-room-page",
        chat.room_name(&room.id),
        design::Nav::Child,
        ladder,
        theme,
    )
    .child(place)
    .into_any_element()
}
