//! The open conversation on a phone: its notices, the timeline and the composer band, under its
//! title when the view has a pane of its own and bare when a frame embeds it.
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
    let post = Target::Post {
        channel: room.id.clone(),
        thread: None,
    };
    let hint = chat.composer_hint(room);
    let fits = chat.fits_content();
    let band = composer::band(chat, Pane::Timeline, post, &hint, cx, theme, ladder);
    let placed = crate::ui::room::composer_placed(cx);
    let band = sensor("chat-room-composer", band).on_bounds(placed);
    let place = div()
        .id("chat-room-place")
        .flex()
        .flex_col()
        .when(fits, |place| place.w_full())
        .when(!fits, |place| place.size_full())
        .children(parts::names_notice(chat, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(parts::confirmation(chat, cx, theme, ladder))
        .child(timeline::list(chat, Pane::Timeline, cx, theme, ladder))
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
