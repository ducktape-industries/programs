//! A thread (Expo `app/(tabs)/chat/[channel]/thread/[root].tsx`, boards 50/51): "Thread" over the
//! channel's name, and the thread conversations-view draws in an embed.
use view::prelude::*;

use super::parts;
use crate::words;
use crate::{Chat, Room};
use view::design::Ladder;

pub(super) fn screen(
    chat: &Chat,
    room: &Room,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let page = design::page(
        "chat-thread-page",
        words::THREAD,
        design::Nav::back(chat.pages(cx).depth(), back),
        ladder,
        theme,
    );
    let page = match chat.info(&room.id) {
        Some(_) if chat.choices_are_out() => page,
        Some(info) => {
            let room = format!("#{}", info.channel.name);
            match chat.draws_full_width(cx) {
                true => page.mark(beside_the_title(room, theme, ladder)),
                false => page.caption(room),
            }
        }
        None => page,
    };
    let Some(root) = room.thread else {
        return page.into_any_element();
    };
    let over = parts::names_notice(chat, cx, theme, ladder);
    page.children(parts::band("chat-thread-over", over, ladder))
        .children(parts::settings_started_again(chat, cx, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .child(crate::ui::room::frame(
            chat,
            "chat-thread-frame",
            &room.id,
            Some(root),
            cx,
            (theme, ladder),
        ))
        .into_any_element()
}

fn beside_the_title(room: String, theme: &Theme, ladder: &Ladder) -> AnyElement {
    design::one_line(div().min_w_0(), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(room)
        .into_any_element()
}
