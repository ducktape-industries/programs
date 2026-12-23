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
        design::Nav::back(chat.pages().depth(), back),
        ladder,
        theme,
    );
    let page = match chat.info(&room.id) {
        Some(info) => page.caption(format!("#{}", info.channel.name)),
        None => page,
    };
    let Some(root) = room.thread else {
        return page.into_any_element();
    };
    page.children(parts::names_notice(chat, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(parts::confirmation(chat, cx, theme, ladder))
        .children(parts::settings_started_again(chat, cx, theme, ladder))
        .child(crate::ui::room::frame(
            chat,
            "chat-thread-frame",
            &room.id,
            Some(root),
            cx,
        ))
        .into_any_element()
}
