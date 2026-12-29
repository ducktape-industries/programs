//! The open conversation on a phone: its notices, the timeline, what is under way where words take
//! the whole width, and the composer band, under its title when the view has a pane of its own and
//! bare when a frame embeds it.
use view::prelude::*;

use super::{composer, parts, timeline};
use crate::composer::Target;
use crate::ui::dropped::{lit, takes_files};
use crate::ui::floating;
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
        let pane = Pane::Thread(root);
        let thread = div()
            .id("chat-thread-alone")
            .relative()
            .map(|thread| chat.frame_box(thread))
            .flex()
            .flex_col();
        return takes_files(chat, thread, pane, cx)
            .children(parts::above(chat, cx, theme, ladder))
            .children(alone)
            .children(lit(chat, pane, theme))
            .into_any_element();
    }
    let band = (!chat.inline).then(|| {
        let (post, hint) = (Target::to(room, None), chat.composer_hint(room));
        composer::band(chat, Pane::Timeline, post, &hint, cx, theme, ladder)
    });
    let unanswered = crate::ui::standstill::lines(chat, Pane::Timeline, cx, theme, ladder);
    let under_way = crate::ui::strip::strip(chat, Pane::Timeline, cx, theme, ladder);
    let place = div()
        .id("chat-room-place")
        .relative()
        .map(|room| chat.frame_box(room))
        .flex()
        .flex_col();
    let place = takes_files(chat, place, Pane::Timeline, cx);
    let words = parts::above(chat, cx, theme, ladder)
        .into_iter()
        .chain([timeline::list(Pane::Timeline, cx, theme, ladder)])
        .chain(unanswered)
        .chain(under_way);
    let place = match band {
        Some(band) if chat.floats => {
            let row = match chat.write_gate().is_some() {
                true => floating::notices_row(chat, band, cx, theme),
                false => floating::fields_row(chat, band, (ladder.hit, None), cx, theme),
            };
            floating::stacked(chat, place, words.collect(), row.into_any_element())
        }
        band => place.children(words).children(band),
    };
    let place = place
        .children(lit(chat, Pane::Timeline, theme))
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
