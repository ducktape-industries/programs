//! A thread (Expo `app/(tabs)/chat/[channel]/thread/[root].tsx`, boards 50/51): the root, its replies,
//! its unfinished linked work (`ui/foot.rs`, or `strip.rs` where words take the whole width) and the
//! composer that replies in it; the same body drawn under its root when threads open below, and only
//! the replies, in flow, where the place has none.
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
    let unanswered = crate::ui::standstill::lines(chat, pane, cx, theme, ladder);
    if chat.inline {
        let list = timeline::list(pane, cx, theme, ladder);
        return [list].into_iter().chain(unanswered).collect();
    }
    let target = Target::to(room, Some(root));
    let band = composer::band(
        chat,
        pane,
        target,
        &words::REPLY_IN_THREAD,
        cx,
        theme,
        ladder,
    );
    let foot = match crate::ui::strip::stands(chat) {
        true => crate::ui::strip::strip(chat, pane, cx, theme, ladder),
        false => crate::ui::foot::foot(chat, root, cx, theme, ladder),
    };
    let list = timeline::list(pane, cx, theme, ladder);
    [list]
        .into_iter()
        .chain(unanswered)
        .chain(foot)
        .chain([band.into_any_element()])
        .collect()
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
        let look = (theme, ladder);
        let heard = crate::heard::line(chat, pane, reply, Vec::new());
        let row = super::message::row(chat, reply, pane, (at, heard), &shared, cx, look);
        rows.push(crate::listing::edged(
            chat,
            pane,
            (at, at + 1 == count),
            &reply.id,
            row,
            cx,
            look,
        ));
    }
    let list = div()
        .id("chat-thread-replies")
        .role(Role::Feed)
        .aria_label(crate::ui::full::held_in(pane));
    chat.holding(pane, count, list)
        .w_full()
        .flex()
        .flex_col()
        .relative()
        .children(rows)
        .children(crate::heard::told(chat, pane, cx))
        .into_any_element()
}
