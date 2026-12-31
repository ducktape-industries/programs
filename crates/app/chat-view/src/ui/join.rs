//! What joining shows over a room's conversation: the strip while the reader reads a channel they
//! have not joined. A conversation rests at its foot, and the first post there joins the room, so from
//! above it the strip leaves without moving the post that has just come, nor the message box.
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::words;
use view::design::Ladder;

pub(crate) fn above(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let reading_unjoined = chat.reading_unjoined();
    reading_unjoined.then(|| reading(chat, cx, theme, ladder))
}

fn strip(id: &'static str, line: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .p(design::space::SM)
        .bg(theme.surface)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(div().flex_1().min_w_0().child(line))
}

fn room_name(chat: &Chat) -> String {
    (chat.room_info())
        .map(|info| info.channel.name.clone())
        .unwrap_or_default()
}

fn reading(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let join = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.join_room(true, cx)
    });
    strip("chat-room-reading", words::reading(&room_name(chat)), theme)
        .child(
            design::button("chat-room-reading-join", words::JOIN, ladder, theme, join)
                .kind(design::Kind::Primary)
                .enabled(chat.session.connected)
                .busy(chat.waits_for_its_seat(&chat.room_id())),
        )
        .into_any_element()
}
