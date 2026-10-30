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
use view::{Div, FontWeight};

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
        .child(match view.open_topic_row().filter(|topic| topic.closed) {
            Some(topic) => super::topics::closed_bar(view, topic, ladder, theme, cx),
            None => composer(view, history.peer, alone || touch, ladder, theme, cx),
        })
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
    let topic = view.open_topic_row();
    let muted = match topic {
        Some(topic) => topic.muted_until > super::now(view),
        None => view
            .chats
            .dialogs
            .iter()
            .find(|dialog| dialog.peer == peer)
            .is_some_and(|dialog| dialog.state.muted_until > super::now(view)),
    };
    let title = topic.map_or_else(|| view.peer_name(peer), |topic| topic.title.clone());
    let status = match topic {
        Some(_) => Some(view.peer_name(peer)),
        None => status_line(view, peer),
    };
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
        .child(match topic {
            Some(topic) => super::topics::icon(
                view,
                topic.id,
                &topic.title,
                topic.color,
                topic.emoji,
                40.,
                theme,
            ),
            None => face(view, peer, 40., theme.background, theme),
        })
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
                                .child(title),
                        )
                        .when(muted, |line| {
                            line.child(design::icon("bell-off", design::rem(14.)).text_color(quiet))
                        }),
                )
                .children(status.map(|status| {
                    div()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(quiet)
                        .child(status)
                })),
        )
        .children(
            topic.map(|topic| super::topics::menu_button(view, topic.id, touch, ladder, theme, cx)),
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
) -> AnyElement {
    let narrow = alone || touch;
    let side = match narrow {
        true => PHONE_SIDE_PADDING,
        false => SIDE_PADDING,
    };
    let lone = |child: AnyElement| {
        div()
            .id("history")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_end()
            .px(px(side))
            .pt(px(16.))
            .pb(px(20.))
            .child(child)
            .into_any_element()
    };
    if !history.loaded {
        return lone(centred(lone_line(words::READING_MESSAGES, theme)).into_any_element());
    }
    if history.messages.is_empty() {
        return lone(
            design::empty_state(
                "empty-messages",
                "message-circle",
                words::NO_MESSAGES,
                words::NO_MESSAGES_DETAIL,
                ladder,
                theme,
            )
            .into_any_element(),
        );
    }
    let lines = lines(view, history);
    let state = history.drawn(lines.iter().map(|line| line.id).collect());
    let first = history.messages.keys().next().copied();
    let first = first.filter(|_| history.more);
    let last = lines.len() - 1;
    let theme = *theme;
    view::list(
        "history",
        state,
        cx.processor(move |view: &mut Telegram, index: usize, _window, cx| {
            let seen: &Telegram = view;
            let line = lines[index];
            let bubble = seen.history.as_ref().and_then(|history| {
                let message = history.messages.get(&line.id)?;
                Some(bubble::line(
                    seen, history, message, line.run, narrow, touch, &theme,
                ))
            });
            let drawn = div()
                .flex()
                .flex_col()
                .children(line.day.map(|date| day_chip(seen, date, &theme)))
                .children(line.unread.then(|| unread_divider(side, &theme)))
                .child(div().pt(px(line.gap)).children(bubble))
                .into_any_element();
            let drawn = match (index, first) {
                (0, Some(first)) => {
                    let reached = cx.listener(|view, _: &Bounds<Pixels>, _window, cx| {
                        view.read_history(true, cx);
                    });
                    sensor(format!("history-first-{first}"), drawn)
                        .on_bounds(reached)
                        .into_any_element()
                }
                _ => drawn,
            };
            let top = if index == 0 { 16. } else { 0. };
            let bottom = if index == last { 20. } else { 0. };
            div()
                .id(format!("row-{}", line.id))
                .px(px(side))
                .pt(px(top))
                .pb(px(bottom))
                .child(drawn)
                .into_any_element()
        }),
    )
    .flex_1()
    .min_h_0()
    .into_any_element()
}

#[derive(Clone, Copy)]
struct Line {
    id: i32,
    day: Option<i32>,
    unread: bool,
    run: Run,
    gap: f32,
}

fn lines(view: &Telegram, history: &History) -> Vec<Line> {
    let group = !matches!(history.peer, Peer::User(_));
    let list: Vec<&Message> = history.messages.values().collect();
    let first_unread = history.unread_after.and_then(|read| {
        list.iter()
            .find(|message| message.id > read && !message.out)
            .map(|message| message.id)
    });
    let mut lines = Vec::new();
    for (index, message) in list.iter().enumerate() {
        let above = index.checked_sub(1).map(|above| list[above]);
        let below = list.get(index + 1).copied();
        let starts_a_day = above.is_none_or(|above| !same_day(view, above.date, message.date));
        let unread_starts_here = first_unread == Some(message.id);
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
        lines.push(Line {
            id: message.id,
            day: starts_a_day.then_some(message.date),
            unread: unread_starts_here,
            run,
            gap,
        });
    }
    lines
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
