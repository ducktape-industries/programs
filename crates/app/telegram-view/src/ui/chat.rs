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
use view::wire::keyboard::{Key, Named};
use view::{Div, FontWeight, Modifiers, Stateful, wire};

const COMPOSER_TALLEST: f32 = 200.;
const COMPOSER_LINES: f32 = 2.;
const ONE_ROW_COMPOSER_LINES: f32 = 1.;
const SIDE_PADDING: f32 = design::spacing::XL as f32;
const PHONE_SIDE_PADDING: f32 = design::spacing::SM as f32;
const RUN_GAP: f32 = design::spacing::LG as f32;
const IN_RUN_GAP: f32 = design::spacing::HAIR as f32;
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
        .children(pinned_bar(view, history.peer, ladder, theme))
        .child(messages(view, history, alone, touch, ladder, theme, cx))
        .children(strips(view, theme))
        .children(
            connect_button(view, ladder, theme, cx)
                .map(|button| div().mx(px(16.)).mb(px(8.)).child(button)),
        )
        .child(match view.open_topic_row().filter(|topic| topic.closed) {
            Some(topic) => super::topics::closed_bar(view, topic, ladder, theme, cx),
            None => composer(view, history.peer, alone || touch, touch, ladder, theme, cx),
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
    let photo = match touch {
        true => ladder.avatar,
        false => design::Face::of(40.),
    };
    let muted = match topic {
        Some(topic) => topic.muted_until > super::now(view),
        None => view
            .chats
            .dialogs
            .iter()
            .find(|dialog| dialog.peer == peer)
            .is_some_and(|dialog| dialog.state.muted_until > super::now(view)),
    };
    let post = view.history.as_ref().and_then(|history| history.comments);
    let title = match (post, topic) {
        (Some(_), _) => words::COMMENTS.to_owned(),
        (None, Some(topic)) => topic.title.clone(),
        (None, None) => view.peer_name(peer),
    };
    let status = match (post, topic) {
        (Some(post), _) => Some(view.peer_name(post.channel)),
        (None, Some(_)) => Some(view.peer_name(peer)),
        (None, None) => status_line(view, peer),
    };
    let online_now = post.is_none() && topic.is_none() && status.as_deref() == Some(words::ONLINE);
    let quiet = theme.muted;
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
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
                photo.side.0 * design::ROOT as f32,
                theme,
            ),
            None => face(
                view,
                post.map_or(peer, |post| post.channel),
                photo,
                theme.background,
                theme,
            ),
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
                            design::heading("chat-title", title, 1, theme)
                                .min_w_0()
                                .truncate(),
                        )
                        .when(muted, |line| {
                            line.child(
                                design::icon("bell-off", ladder.icon_row).text_color(theme.faint),
                            )
                        }),
                )
                .children(status.map(|status| {
                    match online_now {
                        true => design::status("chat-status", status, design::Tone::Good, theme)
                            .text_type(ladder.secondary)
                            .into_any_element(),
                        false => div()
                            .truncate()
                            .text_type(ladder.secondary)
                            .text_color(quiet)
                            .child(status)
                            .into_any_element(),
                    }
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

fn pinned_bar(
    view: &Telegram,
    peer: Peer,
    ladder: &design::Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let pinned = view.chats.profiles.get(&peer)?.pinned_message.as_ref()?;
    let (_, text) = super::list::gist(view, pinned);
    Some(
        design::row("pinned", ladder, theme)
            .flex_none()
            .min_h(ladder.row_tall)
            .child(design::lead(
                design::icon("pin", ladder.icon_row).text_color(theme.muted),
            ))
            .child(
                design::row_words(
                    design::row_title(words::PINNED_MESSAGE, ladder, theme)
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(design::row_caption(text, ladder, theme)),
            ),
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
            .py(design::space::BLOCK)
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
    let newest = history
        .messages
        .keys()
        .next_back()
        .copied()
        .filter(|_| history.newer);
    let last = lines.len() - 1;
    let theme = *theme;
    let ladder = *ladder;
    view::list(
        "history",
        state,
        cx.processor(move |view: &mut Telegram, index: usize, _window, cx| {
            let seen: &Telegram = view;
            let line = lines[index];
            let bubble = seen.history.as_ref().and_then(|history| {
                let message = history.messages.get(&line.id)?;
                Some(bubble::line(
                    seen, history, message, line.run, narrow, touch, cx,
                ))
            });
            let drawn = div()
                .flex()
                .flex_col()
                .children(line.day.map(|date| day_chip(seen, date, &ladder, &theme)))
                .children(line.unread.then(|| unread_divider(side, &ladder, &theme)))
                .child(super::swipe::message_row(
                    seen, line.id, line.gap, bubble, &ladder, &theme, cx,
                ))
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
            let drawn = match newest.filter(|_| index == last) {
                Some(newest) => {
                    let reached = cx.listener(|view, _: &Bounds<Pixels>, _window, cx| {
                        view.read_newer(cx);
                    });
                    sensor(format!("history-last-{newest}"), drawn)
                        .on_bounds(reached)
                        .into_any_element()
                }
                None => drawn,
            };
            let edge = design::spacing::BLOCK as f32;
            let top = if index == 0 { edge } else { 0. };
            let bottom = if index == last { edge } else { 0. };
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

fn day_chip(view: &Telegram, date: i32, ladder: &design::Ladder, theme: &Theme) -> Div {
    let label = match days_before_now(view, date) {
        0 => words::TODAY.to_owned(),
        1 => words::YESTERDAY.to_owned(),
        _ => day_label(date.max(0) as u64 * 1000),
    };
    div()
        .flex()
        .justify_center()
        .py(design::space::LG)
        .child(design::eyebrow(label, ladder, theme))
}

fn unread_divider(side: f32, ladder: &design::Ladder, theme: &Theme) -> Div {
    div()
        .mx(px(-side))
        .my(design::space::LG)
        .py(design::space::XXS)
        .flex()
        .justify_center()
        .bg(theme.surface)
        .child(design::eyebrow(words::UNREAD_MESSAGES, ladder, theme))
}

fn resting_height(ladder: &design::Ladder, lines: f32) -> f32 {
    let line = ladder.body.line.map_or(ladder.body.size.0, |line| line.0) * design::ROOT as f32;
    let padding = 2. * design::spacing::SM as f32;
    (lines * line + padding).max(ladder.control.0 * design::ROOT as f32)
}

fn composer(
    view: &Telegram,
    peer: Peer,
    narrow: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let can_send = view.live.ready;
    let (side, below, field_side, lines) = match narrow {
        true => (
            design::space::SM,
            design::space::SM,
            design::space::SM,
            ONE_ROW_COMPOSER_LINES,
        ),
        false => (
            design::space::XL,
            design::space::BLOCK,
            design::space::LG,
            COMPOSER_LINES,
        ),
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
                .px(side)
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
    let replying = super::swipe::replying_bar(view, ladder, theme, cx).map(|bar| bar.mx(side));
    let attach = design::icon_button(
        "attach",
        design::icon("paperclip", ladder.icon),
        "Attach file",
        ladder,
        theme,
        cx.listener(|view: &mut Telegram, _, _, cx| view.pick_upload(cx)),
    )
    .enabled(can_send);
    let stickers = design::icon_button(
        "stickers",
        design::icon("sticker", ladder.icon),
        words::STICKERS,
        ladder,
        theme,
        cx.listener(|view: &mut Telegram, _, _, cx| view.open_stickers(cx)),
    )
    .enabled(can_send);
    let send = design::button(
        "send",
        words::SEND,
        ladder,
        theme,
        cx.listener(|view: &mut Telegram, _, _, cx| view.send_text(cx)),
    )
    .kind(design::Kind::Primary);
    let enter = wire::KeyClaim {
        key: Key::Named(Named::Enter),
        modifiers: Modifiers::default(),
        command: false,
    };
    let paste = wire::KeyClaim {
        key: Key::Character("v".into()),
        modifiers: Modifiers::default(),
        command: true,
    };
    let field = Textarea::new("compose", &view.compose, words::MESSAGE)
        .quiet()
        .placeholder(words::MESSAGE)
        .read_only(!can_send)
        .claims(match touch {
            true => vec![paste],
            false => vec![enter, paste],
        })
        .on_key(
            cx.listener(|view: &mut Telegram, key: &KeyDownEvent, _, cx| {
                match key.keystroke.key.as_str() {
                    "v" => view.paste(cx),
                    _ => view.send_text(cx),
                }
            }),
        )
        .w_full()
        .whitespace_normal()
        .min_h(px(resting_height(ladder, lines)))
        .max_h(px(COMPOSER_TALLEST))
        .px(field_side)
        .py(design::space::SM)
        .bg(theme.background)
        .text_type(ladder.body);
    let framed = div()
        .mx(side)
        .mb(below)
        .border_1()
        .border_color(theme.border_strong)
        .flex();
    let framed = match narrow {
        true => framed
            .items_end()
            .gap(design::space::XXS)
            .p(design::space::XXS)
            .child(attach)
            .child(div().flex_1().min_w_0().child(field))
            .child(stickers)
            .child(send),
        false => framed.flex_col().child(field).child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(design::space::XXS)
                .p(design::space::XXS)
                .child(attach)
                .child(stickers)
                .child(div().ml_auto().child(send)),
        ),
    };
    div()
        .flex_none()
        .flex()
        .flex_col()
        .children(pending)
        .children(replying)
        .child(framed)
}
