//! A thread (Expo `app/(tabs)/chat/[channel]/thread/[root].tsx`, boards 50/51): "Thread" over the
//! channel's name, the root, its replies and the composer that replies in it; the same body drawn
//! under its root when threads open below their message.
use view::prelude::*;

use super::{composer, parts, timeline};
use crate::composer::Target;
use crate::words;
use crate::{Chat, Pane, Room};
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
    let Some(root) = chat.thread_beside().map(|thread| thread.root) else {
        return page.into_any_element();
    };
    page.children(parts::names_notice(chat, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(parts::confirmation(chat, cx, theme, ladder))
        .children(body(chat, room, root, cx, theme, ladder))
        .into_any_element()
}

pub(crate) fn body(
    chat: &Chat,
    room: &Room,
    root: u64,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let pane = Pane::Thread(root);
    if chat.inline_post().is_some() {
        return vec![timeline::list(chat, pane, cx, theme, ladder)];
    }
    let target = Target::Post {
        channel: room.id.clone(),
        thread: Some(root),
    };
    let band = composer::band(
        chat,
        pane,
        target,
        words::REPLY_IN_THREAD,
        cx,
        theme,
        ladder,
    );
    vec![
        timeline::list(chat, pane, cx, theme, ladder),
        band.into_any_element(),
    ]
}

pub(crate) fn replies(
    chat: &Chat,
    root: u64,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    timeline::list(chat, Pane::Thread(root), cx, theme, ladder)
}
