//! The open chat: its header, the pinned message, the messages by day and run, and the composer.
use super::bubble::{self, Run};
use super::{
    HEAD_HEIGHT, centred, connect_button, day_label, days_before_now, face, lone_line, status_line,
    strips,
};
use crate::Telegram;
use crate::chats::Peer;
use crate::history::{History, Message};
use crate::words;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

const SIDE_PADDING: f32 = 44.;
const PHONE_SIDE_PADDING: f32 = 12.;
const RUN_GAP: f32 = 14.;
const IN_RUN_GAP: f32 = 3.;
const RUN_GAP_SECONDS: i32 = 5 * 60;

pub(super) fn pane(
    view: &Telegram,
    history: &History,
    alone: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(head(view, history.peer, alone, touch, ladder, theme, cx))
        .children(pinned_bar(view, history.peer, theme))
        .child(messages(view, history, alone, touch, ladder, theme, cx))
        .children(strips(view, theme))
        .children(
            connect_button(view, ladder, theme, cx)
                .map(|button| div().mx(px(16.)).mb(px(8.)).child(button)),
        )
        .child(composer(
            view,
            history.peer,
            alone || touch,
            ladder,
            theme,
            cx,
        ))
}

fn head(
    view: &Telegram,
    peer: Peer,
    alone: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let muted = view
        .chats
        .dialogs
        .iter()
        .find(|dialog| dialog.peer == peer)
        .is_some_and(|dialog| dialog.state.muted_until > super::now(view));
    let quiet = theme.muted;
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.))
        .pl(px(match alone {
            true => 8.,
            false => 24.,
        }))
        .pr(px(16.))
        .border_b_1()
        .border_color(theme.border)
        .children(alone.then(|| {
            design::icon_button(
                "back",
                design::icon("chevron-left", design::rem(22.)),
                words::BACK,
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| view.close_chat(cx)),
            )
        }))
        .child(face(view, peer, 40., theme.background, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(view.peer_name(peer)),
                        )
                        .when(muted, |line| {
                            line.child(design::icon("bell-off", design::rem(14.)).text_color(quiet))
                        }),
                )
                .children(status_line(view, peer).map(|status| {
                    div()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(quiet)
                        .child(status)
                })),
        );
    match touch {
        true => head.pr(design::CAPSULE_CLEARANCE),
        false => head,
    }
}

fn pinned_bar(view: &Telegram, peer: Peer, theme: &Theme) -> Option<Div> {
    let pinned = view.chats.profiles.get(&peer)?.pinned_message.as_ref()?;
    let (_, text) = super::list::gist(view, pinned);
    Some(
        div()
            .flex_none()
            .h(px(50.))
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(24.))
            .border_b_1()
            .border_color(theme.border)
            .child(div().w(px(2.)).h(px(30.)).bg(theme.foreground))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(words::PINNED_MESSAGE),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(theme.muted)
                            .child(text),
                    ),
            )
            .child(design::icon("pin", design::rem(16.)).text_color(theme.muted)),
    )
}

fn messages(
    view: &Telegram,
    history: &History,
    alone: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let group = !matches!(history.peer, Peer::User(_));
    let narrow = alone || touch;
    let side = match narrow {
        true => PHONE_SIDE_PADDING,
        false => SIDE_PADDING,
    };
    let mut column = div()
        .flex()
        .flex_col()
        .justify_end()
        .min_h_full()
        .px(px(side))
        .pt(px(16.))
        .pb(px(20.));
    if !history.loaded {
        column = column.child(centred(lone_line(words::READING_MESSAGES, theme)));
    }
    let loaded_history_is_empty = history.loaded && history.messages.is_empty();
    if loaded_history_is_empty {
        column = column.child(design::empty_state(
            "empty-messages",
            "message-circle",
            words::NO_MESSAGES,
            words::NO_MESSAGES_DETAIL,
            ladder,
            theme,
        ));
    }
    let list: Vec<&Message> = history.messages.values().collect();
    let first_unread = history.unread_after.and_then(|read| {
        list.iter()
            .find(|message| message.id > read && !message.out)
            .map(|message| message.id)
    });
    for (index, message) in list.iter().enumerate() {
        let above = index.checked_sub(1).map(|above| list[above]);
        let below = list.get(index + 1).copied();
        let starts_a_day = above.is_none_or(|above| !same_day(view, above.date, message.date));
        let unread_starts_here = first_unread == Some(message.id);
        if starts_a_day {
            column = column.child(day_chip(view, message.date, theme));
        }
        if unread_starts_here {
            column = column.child(unread_divider(side, theme));
        }
        let joined_above = above.is_some_and(|above| joined(view, above, message))
            && !starts_a_day
            && !unread_starts_here;
        let joined_below = below
            .is_some_and(|below| joined(view, message, below) && first_unread != Some(below.id));
        let run = Run {
            group,
            first: !joined_above,
            last: !joined_below,
        };
        let gap = match (index, joined_above) {
            (0, _) => 0.,
            (_, true) => IN_RUN_GAP,
            (_, false) => RUN_GAP,
        };
        column = column.child(div().pt(px(gap)).child(bubble::line(
            view, history, message, run, narrow, touch, theme,
        )));
    }
    div()
        .id("history")
        .track_scroll(&history.scroll)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll_wheel(
            cx.listener(|view: &mut Telegram, event: &ScrollWheelEvent, _, cx| {
                let scrolling_up = event.delta.pixel_delta(px(1.)).y > px(0.);
                if scrolling_up {
                    view.read_history(true, cx);
                }
            }),
        )
        .child(column)
}

fn same_day(view: &Telegram, a: i32, b: i32) -> bool {
    days_before_now(view, a) == days_before_now(view, b)
}

fn joined(view: &Telegram, earlier: &Message, later: &Message) -> bool {
    let same_sender = earlier.sender == later.sender;
    let close_in_time = later.date - earlier.date < RUN_GAP_SECONDS;
    let neither_is_a_service_line = earlier.service.is_none() && later.service.is_none();
    same_sender
        && close_in_time
        && neither_is_a_service_line
        && same_day(view, earlier.date, later.date)
}

fn day_chip(view: &Telegram, date: i32, theme: &Theme) -> Div {
    let label = match days_before_now(view, date) {
        0 => words::TODAY.to_owned(),
        1 => words::YESTERDAY.to_owned(),
        _ => day_label(date.max(0) as u64 * 1000),
    };
    div().flex().justify_center().py(px(14.)).child(
        div()
            .px(px(10.))
            .py(px(3.))
            .rounded_full()
            .bg(theme.surface)
            .text_size(px(12.5))
            .text_color(theme.muted)
            .child(label),
    )
}

fn unread_divider(side: f32, theme: &Theme) -> Div {
    div()
        .mx(px(-side))
        .my(px(14.))
        .py(px(5.))
        .flex()
        .justify_center()
        .bg(theme.surface)
        .text_size(px(12.5))
        .text_color(theme.muted)
        .child(words::UNREAD_MESSAGES)
}

fn composer(
    view: &Telegram,
    peer: Peer,
    narrow: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let can_send = view.live.ready;
    let side = match narrow {
        true => 12.,
        false => 24.,
    };
    let pending: Vec<_> = view
        .uploads
        .progress(peer)
        .map(|progress| {
            let id = progress.id;
            let label = if progress.sending {
                format!("Sending {}…", progress.name)
            } else {
                format!(
                    "{} · {} / {} bytes",
                    progress.name, progress.sent, progress.total
                )
            };
            div()
                .id(format!("upload-{id}"))
                .flex()
                .items_center()
                .px(px(side))
                .text_size(ladder.secondary.size)
                .text_color(theme.muted)
                .child(div().flex_1().child(label))
                .when(!progress.sending, |row| {
                    row.child(design::icon_button(
                        "cancel",
                        design::icon("x", ladder.icon),
                        "Cancel upload",
                        ladder,
                        theme,
                        cx.listener(move |view: &mut Telegram, _, _, cx| {
                            view.cancel_upload(id, cx)
                        }),
                    ))
                })
        })
        .collect();
    let row = div()
        .flex_none()
        .flex()
        .items_end()
        .gap(px(10.))
        .px(px(side))
        .pt(px(8.))
        .pb(px(14.))
        .child(
            design::icon_button(
                "attach",
                design::icon("paperclip", ladder.icon),
                "Attach file",
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| view.pick_upload(cx)),
            )
            .enabled(can_send),
        )
        .child(
            Input::new("compose", &view.compose, words::MESSAGE)
                .placeholder(words::MESSAGE)
                .disabled(!can_send)
                .flex_1()
                .min_h(px(44.))
                .px(px(20.))
                .rounded(px(22.))
                .border_1()
                .border_color(theme.surface)
                .bg(theme.surface)
                .text_size(px(14.5))
                .autocorrect(true)
                .suggestions(true)
                .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.send_text(cx))),
        )
        .child(
            div()
                .id("send")
                .size(px(44.))
                .flex_none()
                .rounded_full()
                .bg(theme.foreground)
                .text_color(theme.background)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(words::SEND)
                .focusable()
                .on_click(cx.listener(|view: &mut Telegram, _, _, cx| view.send_text(cx)))
                .child(design::icon("arrow-up", design::rem(20.))),
        );
    div()
        .flex_none()
        .flex()
        .flex_col()
        .children(pending)
        .child(row)
}
