//! A pane's messages (Expo `chat/[channel]/index.tsx` `Timeline`, `thread/[root].tsx`): the room's
//! newest at the foot, a day's separator, "New" over the first unread, "Latest"; a thread's root
//! over its reply count, then its replies. The first row in view pages older in (`listing::edged`).
use view::list as gpui_list;
use view::prelude::*;

use super::message;
use super::parts::{self, HAIRLINE, quiet};
use crate::listing::{Listing, listing};
use crate::message::{ChatMessage, new_day};
use crate::words;
use crate::{Chat, Pane};
use view::FontWeight;
use view::design::Ladder;

pub(super) fn list(
    chat: &Chat,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let inline = matches!(pane, Pane::Thread(_)) && chat.threads_open.below();
    let frame = div()
        .id(match pane {
            Pane::Timeline => "chat-timeline",
            Pane::Thread(_) => "chat-thread-messages",
        })
        .relative()
        .when(inline, |frame| frame.flex_initial())
        .when(!inline, |frame| frame.flex_1())
        .min_h(px(0.))
        .flex()
        .flex_col();
    let Some(room) = &chat.room else {
        return frame.into_any_element();
    };
    if let Some(state) = filtered_state(chat, pane, cx, theme, ladder) {
        return frame.child(state).into_any_element();
    }
    let read = match pane {
        Pane::Timeline => Some(&room.messages),
        Pane::Thread(root) => room.threads.get(&root).map(|thread| &thread.replies),
    };
    if read.is_some_and(|read| matches!(read, Loadable::Loading(_))) {
        return frame
            .child(crate::ui::placeholders::phone_messages(pane, theme, ladder))
            .into_any_element();
    }
    if let Some(refusal) = read.and_then(Loadable::failed) {
        let retry = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.retry_read(pane, cx)
        });
        let refused = design::refused(
            "chat-messages",
            design::sentence(refusal),
            ladder,
            theme,
            retry,
        );
        return frame.child(refused).into_any_element();
    }
    let timeline = pane == Pane::Timeline;
    frame
        .when_some(
            room.older_failed
                .as_deref()
                .filter(|_| timeline && room.older.is_none()),
            |frame, why| {
                frame.child(quiet(
                    "chat-older-failed",
                    words::unreadable_room(why),
                    theme,
                    ladder,
                ))
            },
        )
        .child(rows(chat, pane, cx, theme, ladder))
        .when(timeline && chat.older_loading(), |frame| {
            let label =
                quiet("chat-load-older", words::LOADING_OLDER, theme, ladder).bg(theme.background);
            frame.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(label),
            )
        })
        .when(chat.latest_offered(pane), |frame| {
            frame.child(latest(pane, cx, theme, ladder))
        })
        .into_any_element()
}

fn filtered_state(
    chat: &Chat,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let filter = chat
        .filtered()
        .filter(|filter| pane == Pane::Timeline && filter.rows.is_empty())?;
    if filter.loading {
        let held = crate::ui::placeholders::phone_messages(pane, theme, ladder);
        return Some(held.into_any_element());
    }
    if let Some(refusal) = &filter.failed {
        let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.reread_filter(crate::heard::Heard::Whole, cx);
        });
        let refused = design::refused(
            "chat-filter",
            design::sentence(refusal),
            ladder,
            theme,
            retry,
        );
        return Some(refused.into_any_element());
    }
    let none = quiet(
        "chat-filter-empty",
        words::no_tagged(&filter.tag),
        theme,
        ladder,
    );
    Some(none.into_any_element())
}

fn rows(
    chat: &Chat,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let projection = chat.burst_projection(pane);
    let messages = projection.messages;
    let groups = projection.groups;
    let original_indices = projection.original_indices;
    let Listing {
        shape,
        intro,
        bare,
        state,
        unread,
        answering,
        activity,
        busy,
        held_draft,
    } = listing(chat, pane, &messages, cx);
    let lead = usize::from(intro.is_some());
    let (theme, ladder) = (*theme, *ladder);
    let inline = matches!(pane, Pane::Thread(_)) && chat.threads_open.below();
    let sizing = match inline {
        true => ListSizingBehavior::Infer,
        false => ListSizingBehavior::Auto,
    };
    gpui_list(
        shape.id(),
        state,
        cx.processor(move |chat, index: usize, _window, cx| {
            if let Some(intro) = intro.as_ref().filter(|_| index == 0) {
                return quiet("chat-timeline-intro", intro.clone(), &theme, &ladder)
                    .into_any_element();
            }
            let at = index - lead;
            let Some(message) = messages.get(at) else {
                let after = at - messages.len();
                if bare && after == 0 {
                    return quiet("chat-thread-no-replies", words::NO_REPLIES, &theme, &ladder)
                        .into_any_element();
                }
                let activity_at = activity.then_some(answering.len());
                return match answering.get(after - usize::from(bare)) {
                    Some(draft) => {
                        let seen: &Chat = chat;
                        let held = held_draft.as_ref().filter(|h| h.principal == draft.author);
                        let held = held.map(|holder| {
                            let said = crate::words::since(holder.height);
                            crate::ui::answering::hold(seen, pane, said, (&theme, &ladder), cx)
                        });
                        let face = message::still_face(seen, &draft.author, cx, &theme, &ladder);
                        let frame = |row: view::Stateful<view::Div>| row.px(design::space::BLOCK);
                        let look = (&theme, &ladder);
                        crate::ui::answering::row(seen, draft, look, frame, face, held)
                    }
                    None if activity_at == Some(after - usize::from(bare)) => {
                        crate::activity::draw(
                            chat,
                            pane,
                            &theme,
                            &ladder,
                            cx,
                            |row| row.px(design::space::BLOCK),
                            |chat, author, cx| {
                                message::still_face(chat, author, cx, &theme, &ladder)
                            },
                        )
                    }
                    None => match &busy {
                        Some(holder) => {
                            let frame =
                                |row: view::Stateful<view::Div>| row.px(design::space::BLOCK);
                            crate::ui::answering::busy(
                                chat,
                                pane,
                                holder,
                                (&theme, &ladder),
                                frame,
                                cx,
                            )
                        }
                        None => div().into_any_element(),
                    },
                };
            };
            let marks = match pane {
                Pane::Timeline => marks(chat, &messages, at, unread, &theme, &ladder),
                Pane::Thread(_) => Vec::new(),
            };
            let count = (!chat.threads_open.below() && matches!(pane, Pane::Thread(_)) && at == 0)
                .then(|| replies(message, &theme, &ladder));
            let set = (at + 1, messages.len());
            let row = match groups.get(&message.id).cloned() {
                Some(burst) => {
                    let original = burst
                        .expanded
                        .then(|| message::row(chat, message, pane, set, cx, &theme, &ladder));
                    crate::ui::bursts::row(pane, burst, original, cx, &theme, &ladder)
                }
                None => message::row(chat, message, pane, set, cx, &theme, &ladder),
            };
            let row = match marks.is_empty() && count.is_none() {
                true => row,
                false => div()
                    .id(format!("chat-message-{}-marked", message.id))
                    .w_full()
                    .flex()
                    .flex_col()
                    .children(marks)
                    .child(row)
                    .children(count)
                    .into_any_element(),
            };
            let unfolded_below = pane == Pane::Timeline && chat.threads_open.below();
            let thread = unfolded_below
                .then(|| crate::ui::below::thread(chat, message.seq, true, cx, &theme, &ladder))
                .flatten();
            let row = match thread {
                Some(thread) => div()
                    .id(format!("chat-message-{}-unfolded", message.id))
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(row)
                    .child(thread)
                    .into_any_element(),
                None => row,
            };
            crate::listing::edged(chat, pane, original_indices[at], &message.id, row, cx)
        }),
    )
    .with_sizing_behavior(sizing)
    .map(|list| match pane {
        Pane::Timeline => list.py(design::space::SM),
        Pane::Thread(_) => list.pb(design::space::LG),
    })
    .when(inline, |list| list.flex_initial())
    .when(!inline, |list| list.flex_1())
    .min_h(px(0.))
    .w_full()
}

fn marks(
    chat: &Chat,
    messages: &[ChatMessage],
    at: usize,
    unread: Option<u64>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let message = &messages[at];
    let day = new_day(messages, at, chat.today).map(|label| {
        separator(
            format!("chat-day-{}", message.id),
            label,
            false,
            theme,
            ladder,
        )
    });
    let new = (unread == Some(message.seq)).then(|| {
        separator(
            "chat-unread-marker".into(),
            "New".into(),
            true,
            theme,
            ladder,
        )
    });
    day.into_iter().chain(new).collect()
}

fn separator(
    id: String,
    label: String,
    danger: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let tone = match danger {
        true => theme.danger,
        false => theme.muted,
    };
    let rule = || {
        div()
            .h(HAIRLINE)
            .flex_1()
            .bg(if danger { theme.danger } else { theme.border })
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.caption)
        .text_color(tone)
        .child(rule())
        .child(label)
        .child(rule())
        .into_any_element()
}

fn replies(root: &ChatMessage, theme: &Theme, ladder: &Ladder) -> AnyElement {
    div()
        .id(format!("chat-message-{}-reply-separator", root.id))
        .flex()
        .items_center()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .text_type(ladder.caption)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted)
        .child(design::plural(root.reply_count, "reply", "replies"))
        .into_any_element()
}

fn latest(pane: Pane, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| chat.jump_latest(pane, cx));
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(design::space::LG)
        .flex()
        .justify_center()
        .child(parts::small_button(
            match pane {
                Pane::Timeline => "chat-jump-latest-button",
                Pane::Thread(_) => "chat-thread-jump-latest-button",
            },
            "arrow-down",
            "Latest",
            theme,
            ladder,
            open,
        ))
        .into_any_element()
}
