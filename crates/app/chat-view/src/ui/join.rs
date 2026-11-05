//! What joining shows where a room is written: the strip over a channel's composer while the
//! reader reads a channel they have not joined, the ask before a send that mentions an account
//! the room has not seated, and the muted line chat writes in a timeline where someone joined.
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::composer::Target;
use crate::message::ChatMessage;
use crate::words;
use view::design::Ladder;

pub(crate) fn above(
    chat: &Chat,
    target: &Target,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let mut above = Vec::new();
    let top = matches!(target, Target::Post { thread: None, .. });
    let reads_unjoined = top && chat.reading_unjoined();
    if reads_unjoined {
        above.push(reading(chat, cx, theme, ladder));
    }
    let key = target.key();
    let asked = (chat.invite_ask.as_ref()).filter(|ask| ask.target.key() == key);
    if let Some(ask) = asked {
        above.push(invite(chat, &ask.missing, cx, theme, ladder));
    }
    above
}

fn strip(id: &'static str, line: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .p_2()
        .bg(theme.surface)
        .text_size(design::text::SECONDARY)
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
                .enabled(chat.session.connected),
        )
        .into_any_element()
}

fn invite(
    chat: &Chat,
    missing: &[chat::Principal],
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let names = chat.names.ready();
    let named: Vec<String> = (missing.iter())
        .map(|peer| names.map_or_else(|| crate::names::unnamed(peer), |names| names.member(peer)))
        .collect();
    let invite = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.answer_invite(true, cx)
    });
    let send = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.answer_invite(false, cx)
    });
    let line = words::not_in_room(&named.join(", "), &room_name(chat));
    strip("chat-invite-ask", line, theme)
        .child(
            design::button(
                "chat-invite-and-send",
                words::INVITE_AND_SEND,
                ladder,
                theme,
                invite,
            )
            .kind(design::Kind::Primary),
        )
        .child(design::button(
            "chat-send-without-inviting",
            words::SEND_WITHOUT_INVITING,
            ladder,
            theme,
            send,
        ))
        .into_any_element()
}

pub(crate) fn line(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    chat::joined_by(&message.id, &message.blocks)?;
    let line = div()
        .id(format!("chat-message-{}-joined", message.id))
        .cursor_text()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(message.body.clone());
    Some(line.into_any_element())
}
