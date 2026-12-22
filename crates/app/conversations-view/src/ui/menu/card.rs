//! An author's card, opened from their face or name: who they are, whom an agent answers, and the
//! ways to a direct room with them and to their profile. The popover draws it here; the phone draws
//! the same `who` in a sheet.
use view::prelude::*;

use super::{Item, Press};
use crate::ui::badge;
use crate::{Conversation, Menu, Pane};
use chat_contract::Principal;
use conversations_contract::view::Names;
use view::design::Ladder;

pub(crate) const SEND_MESSAGE: &str = "chat-card-send-message";
pub(crate) const OPEN_PROFILE: &str = "chat-card-open-profile";
const PICTURE: &str = "chat-card-picture";
const WIDTH: f32 = 280.;

pub fn focus_key(chat: &Conversation, pane: Pane, seq: u64) -> &'static str {
    let offers_message = chat
        .author(pane, seq)
        .is_some_and(|author| chat.may_message(&author));
    match offers_message {
        true => SEND_MESSAGE,
        false => OPEN_PROFILE,
    }
}

pub(super) fn card(
    chat: &Conversation,
    menu: &Menu,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(author) = chat.author(menu.pane, menu.seq) else {
        return div().into_any_element();
    };
    let Some(account) = author.account() else {
        return div().into_any_element();
    };
    let send = chat.may_message(&author).then(|| {
        let peer = author.clone();
        let press = Box::new(cx.listener(move |chat, _: &ClickEvent, _, cx| {
            cx.notify();
            chat.message_author(peer.clone(), cx);
        })) as Press;
        Item::text(SEND_MESSAGE, "Send message", Some(press), *theme)
    });
    let open = Box::new(cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.close_menu();
        cx.notify();
        chat.open_link(account.to_string(), cx);
    })) as Press;
    let profile = Item::text(OPEN_PROFILE, "Open profile", Some(open), *theme);
    div()
        .id("chat-card")
        .w(px(WIDTH))
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .child(who(chat, &author, account, cx, theme, ladder))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .children(send)
                .child(profile),
        )
        .into_any_element()
}

pub(crate) fn who(
    chat: &Conversation,
    author: &Principal,
    account: u64,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let name = names.member(author);
    let agent = crate::message::agent(names, author);
    let mut who = div().flex().flex_col().items_start().gap_1().child(
        div()
            .id("chat-card-name")
            .text_size(design::text::BODY)
            .font_weight(view::FontWeight::SEMIBOLD)
            .child(name.clone()),
    );
    if let Some(label) = names.badge(author) {
        let (foreground, background) = match agent {
            true => (theme.agent, theme.agent_soft),
            false => (theme.muted, theme.surface_raised),
        };
        who = who.child(badge(
            "chat-card-badge",
            label,
            ladder,
            foreground,
            background,
        ));
    }
    let anyone = identity_contract::Ownership::Anyone;
    let answers = (chat.ownerships.ready())
        .filter(|_| agent)
        .map(|ownerships| {
            crate::names::answers(names, ownerships.get(&account).unwrap_or(&anyone))
        });
    let answers = answers.map(|line| {
        div()
            .id("chat-card-answers")
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(line)
    });
    let picture = chat.faces.of(account, cx);
    let pictured = picture.is_some();
    let face = avatar(
        "chat-card-avatar",
        &name,
        agent,
        picture,
        theme.surface_raised,
        theme,
    );
    let face = match pictured {
        true => {
            let enlarge = {
                let name = name.clone();
                cx.listener(move |chat, _: &ClickEvent, _, cx| {
                    chat.enlarge_face(account, name.clone(), cx)
                })
            };
            div()
                .id(PICTURE)
                .role(Role::Button)
                .aria_label(format!("Open {name}’s picture"))
                .focusable()
                .cursor_pointer()
                .on_click(enlarge)
                .child(face)
                .into_any_element()
        }
        false => face.into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().flex().items_center().gap_2().child(face).child(who))
        .children(answers)
        .into_any_element()
}

fn avatar(
    id: impl Into<ElementId>,
    name: &str,
    agent: bool,
    picture: Option<std::sync::Arc<view::Image>>,
    fill: view::Hsla,
    theme: &Theme,
) -> impl IntoElement {
    let pictured = picture.is_some();
    let face = design::avatar_with(name, picture, design::size::AVATAR_LG, theme).bg(fill);
    let face = match agent {
        true => design::agent_tint(face, pictured, theme),
        false => face,
    };
    face.id(id)
        .text_color(theme.foreground)
        .text_size(design::text::CAPTION)
}
