//! A thread (Expo `app/(tabs)/chat/[channel]/thread/[root].tsx`, boards 50/51): "Thread" over the
//! channel's name, the root, its replies and the composer that replies in it; the same body drawn
//! under its root when threads open below their message, and only the replies, in flow, where the
//! place has no threads.
use view::prelude::*;

use super::{composer, timeline};
use crate::composer::Target;
use crate::words;
use crate::{Conversation, Pane, Room};
use view::design::Ladder;

pub(crate) fn body(
    chat: &Conversation,
    room: &Room,
    root: u64,
    cx: &mut Context<Conversation>,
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
    chat: &Conversation,
    root: u64,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let pane = Pane::Thread(root);
    let replies = chat.messages(pane);
    let count = replies.len();
    let mut rows = Vec::with_capacity(count);
    let shared = crate::ui::message::Shared::of(chat);
    for (at, reply) in replies.iter().enumerate() {
        let set = (at + 1, count);
        let row = super::message::row(chat, reply, pane, set, &shared, cx, (theme, ladder));
        rows.push(row);
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .children(rows)
        .into_any_element()
}
