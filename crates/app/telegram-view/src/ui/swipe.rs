//! What a sideways drag shows: a chat row's Archive and Delete under it with the confirm to
//! delete, and a message's reply hint with the reply bar over the composer.
use crate::Telegram;
use crate::chats::{Dialog, Peer};
use crate::swipe::{self, Row};
use crate::words;
use view::prelude::*;
use view::wire::Pans;
use view::{Div, FontWeight, Stateful};

pub(super) fn chat_row(
    view: &Telegram,
    dialog: &Dialog,
    row: Stateful<Div>,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let peer = dialog.peer;
    let reach = swipe::chat_actions_width(ladder);
    let offset = view
        .swipe
        .offset(Row::Chat(peer), view.chat_row_rest(peer, reach))
        .clamp(-reach, 0.);
    let panned = cx.listener(
        move |view: &mut Telegram, event: &ScrollWheelEvent, window, cx| {
            view.chat_row_panned(peer, event, window, cx)
        },
    );
    div()
        .id(format!("chat-{}-swipe", peer.key()))
        .relative()
        .flex_none()
        .overflow_hidden()
        .on_scroll_wheel(panned)
        .when(offset >= 0., |shut| shut.pans(Pans::Left))
        .when(offset < 0., |swiped| {
            swiped.child(chat_actions(dialog, reach, ladder, theme, cx))
        })
        .child(row.relative().left(px(offset)))
}

fn chat_actions(
    dialog: &Dialog,
    reach: f32,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let peer = dialog.peer;
    let archived = dialog.state.archived;
    let key = peer.key();
    let (archive_icon, archive_label) = match archived {
        true => ("archive-restore", words::UNARCHIVE),
        false => ("archive", words::ARCHIVE),
    };
    let (delete_icon, delete_label) = match peer {
        Peer::User(_) => ("trash", words::DELETE_CHAT),
        Peer::Group(_) | Peer::Channel(_) => ("log-out", words::LEAVE_CHAT),
    };
    let ink = theme.primary_foreground;
    let action = |id: String, icon: &'static str, label: &'static str, ground: Hsla| {
        div()
            .id(id)
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(design::space::XXS)
            .bg(ground)
            .text_color(ink)
            .text_type(ladder.caption)
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .aria_label(label)
            .child(design::icon(icon, ladder.icon))
            .child(label)
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(reach))
        .flex()
        .child(
            action(
                format!("chat-{key}-archive"),
                archive_icon,
                archive_label,
                theme.primary,
            )
            .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| {
                view.archive_chat(peer, !archived, cx)
            })),
        )
        .child(
            action(
                format!("chat-{key}-delete"),
                delete_icon,
                delete_label,
                theme.danger,
            )
            .on_click(
                cx.listener(move |view: &mut Telegram, _, _, cx| view.ask_to_delete_chat(peer, cx)),
            ),
        )
}

pub(super) fn delete_sheet(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<AnyElement> {
    let peer = view.chats.deleting?;
    let leaving = !matches!(peer, Peer::User(_));
    let (verb, icon) = match leaving {
        true => (words::LEAVE_CHAT, "log-out"),
        false => (words::DELETE_CHAT, "trash"),
    };
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.keep_chat(cx));
    Some(
        design::sheet("delete-chat", words::DELETE_CHAT_TITLE, ladder, theme)
            .on_dismiss(dismiss)
            .child(
                design::sheet_head("delete-chat-head", theme).child(
                    div()
                        .text_type(ladder.body)
                        .child(words::delete_chat_question(&view.peer_name(peer), leaving)),
                ),
            )
            .child(
                design::sheet_row(
                    "delete-chat-confirm",
                    verb,
                    ladder,
                    theme,
                    cx.listener(|view: &mut Telegram, _, _, cx| view.delete_chat(cx)),
                )
                .icon(icon)
                .danger(),
            )
            .child(
                design::sheet_row(
                    "delete-chat-cancel",
                    words::CANCEL,
                    ladder,
                    theme,
                    cx.listener(|view: &mut Telegram, _, _, cx| view.keep_chat(cx)),
                )
                .icon("x"),
            )
            .into_any_element(),
    )
}

pub(super) fn message_row(
    view: &Telegram,
    id: i32,
    gap: f32,
    bubble: Option<impl IntoElement>,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let replies = view
        .history
        .as_ref()
        .and_then(|history| history.messages.get(&id))
        .is_some_and(|message| message.service.is_none());
    let reach = swipe::reply_reach(ladder);
    let pulled = match replies {
        true => view.swipe.offset(Row::Message(id), 0.).clamp(-reach, 0.),
        false => 0.,
    };
    let row = div()
        .id(format!("swipe-{id}"))
        .relative()
        .pt(px(gap))
        .when(pulled < 0., |row| {
            row.child(reply_hint(pulled, reach, ladder, theme))
        })
        .child(div().relative().left(px(pulled)).children(bubble));
    match replies {
        true => row
            .on_scroll_wheel(cx.listener(
                move |view: &mut Telegram, event: &ScrollWheelEvent, window, cx| {
                    view.message_panned(id, event, window, cx)
                },
            ))
            .pans(Pans::Left),
        false => row,
    }
}

fn reply_hint(pulled: f32, reach: f32, ladder: &design::Ladder, theme: &Theme) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(reach))
        .flex()
        .items_center()
        .justify_center()
        .opacity((-pulled / reach).clamp(0., 1.))
        .child(design::icon("reply", ladder.icon).text_color(theme.muted))
}

pub(super) fn replying_bar(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<Stateful<Div>> {
    let history = view.history.as_ref()?;
    let message = history.messages.get(&history.replying?)?;
    let who = match message.out {
        true => words::YOU.to_owned(),
        false => view.peer_name(message.sender),
    };
    let (_, gist) = super::list::gist(view, message);
    Some(
        div()
            .id("replying")
            .mb(design::space::XXS)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .pl(design::space::SM)
            .border_l_2()
            .border_color(theme.primary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_type(ladder.caption)
                            .text_color(theme.primary)
                            .font_weight(FontWeight::MEDIUM)
                            .child(words::replying_to(&who)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_type(ladder.caption)
                            .text_color(theme.muted)
                            .child(gist),
                    ),
            )
            .child(design::icon_button(
                "cancel-reply",
                design::icon("x", ladder.icon),
                words::CANCEL_REPLY,
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| view.cancel_reply(cx)),
            )),
    )
}
