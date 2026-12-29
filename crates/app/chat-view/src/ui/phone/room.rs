//! A room (Expo `app/(tabs)/chat/[channel]/index.tsx`, boards 20-22): its title row (a channel's
//! `#name` over its members and policy, a direct room's person), whose info button opens the room's
//! details; under it the room's notice and the conversation conversations-view draws in an embed.
use view::prelude::*;

use super::parts;
use crate::words;
use crate::{Chat, Room};
use view::design::Ladder;

/// A link may lead to a reply, whose page is the thread's: until that is read, the page has no depth
/// for the thread's to slide over.
fn back_nav(
    chat: &Chat,
    room: &Room,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
) -> design::Nav {
    let depth = chat.pages(cx).depth();
    let is_a_link_on_its_way = room.landing_untaken.is_some() & chat.visits.landed_on(depth);
    match is_a_link_on_its_way {
        true => design::Nav::arriving(back),
        false => super::nav(chat, back, cx),
    }
}

pub(super) fn screen(
    chat: &Chat,
    room: &Room,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let frame = crate::ui::room::conversation(chat, room, cx, theme, ladder);
    if chat.inline {
        return div()
            .id("chat-room-post")
            .w_full()
            .flex()
            .flex_col()
            .child(frame)
            .into_any_element();
    }
    if !crate::place::is_room(&room.id) {
        let place = div()
            .id("chat-room-place")
            .flex()
            .flex_col()
            .size_full()
            .child(frame)
            .into_any_element();
        if chat.framed {
            return place;
        }
        return design::page(
            "chat-room-page",
            chat.room_name(&room.id),
            back_nav(chat, room, back, cx),
            ladder,
            theme,
        )
        .goes_on(super::name_key(&room.id))
        .child(place)
        .into_any_element();
    }
    let page = design::page(
        "chat-room-page",
        chat.room_name(&room.id),
        back_nav(chat, room, back, cx),
        ladder,
        theme,
    )
    .goes_on(super::name_key(&room.id));
    let page = match chat.offers_huddle(chat.huddles.room.as_ref()) {
        true => page.trailing(huddle(chat, cx, theme, ladder)),
        false => page,
    };
    let page = match chat.leads_nowhere() {
        true => page,
        false => page.trailing(info(chat, cx, theme, ladder)),
    };
    let peer = chat.dm_peer_face();
    let page = match chat.dm_peer() {
        Some(_) => {
            let face = design::face(peer, ladder.avatar_inline, theme).id("chat-room-avatar");
            page.leading(design::face_goes_on(super::face_key(&room.id), face))
        }
        None => match caption(chat, room) {
            Some(caption) => page.caption(caption),
            None => page,
        },
    };
    let live = chat.huddles.room.as_ref().map(|live| {
        div()
            .id("chat-room-huddle-live")
            .px(design::space::BLOCK)
            .text_size(design::text::SECONDARY)
            .text_color(theme.success)
            .child(crate::huddles::line(live))
            .into_any_element()
    });
    let line = crate::ui::widget::line(chat, cx, theme, ladder).map(|line| {
        div()
            .px(design::space::BLOCK)
            .child(line)
            .into_any_element()
    });
    let sealed = crate::ui::room::seal_line(chat, theme)
        .map(|line| line.px(design::space::BLOCK).into_any_element());
    let joining = crate::ui::join::above(chat, cx, theme, ladder).map(|strip| {
        div()
            .px(design::space::BLOCK)
            .child(strip)
            .into_any_element()
    });
    let over = (parts::names_notice(chat, cx, theme, ladder).into_iter())
        .chain(live)
        .chain(parts::session_unread(chat, theme, ladder))
        .chain(line)
        .chain(sealed)
        .chain(crate::ui::widget::pinned(chat, cx, theme, ladder))
        .chain(crate::ui::filters::chips(chat, cx, theme, ladder))
        .chain(joining);
    let over = parts::band("chat-room-over", over, ladder);
    let under = crate::ui::room::strip(chat, cx, theme, ladder);
    page.children(over)
        .children(parts::settings_started_again(chat, cx, theme, ladder))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .child(frame)
        .children(parts::band("chat-room-under", under, ladder))
        .into_any_element()
}

fn caption(chat: &Chat, room: &Room) -> Option<String> {
    let channel = &chat.info(&room.id)?.channel;
    if room.seated.is_loading() {
        return Some("\u{a0}".to_owned());
    }
    let policy = words::policy(channel);
    let seated = room.seated.ready().copied().unwrap_or(0);
    Some(match seated {
        0 => policy.to_owned(),
        seated => format!("{} · {policy}", words::members(seated)),
    })
}

fn info(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let glyph = design::icon("info", ladder.icon);
    let label = match chat_contract::is_direct(&chat.room_id()) {
        true => words::CONVERSATION_DETAILS,
        false => words::CHANNEL_DETAILS,
    };
    design::icon_button(
        "chat-room-details",
        glyph,
        label,
        ladder,
        theme,
        cx.listener(|chat, _: &ClickEvent, _window, cx| {
            chat.toggle_details(cx);
            cx.notify();
        }),
    )
    .into_any_element()
}

/// The room's huddle: start one, join the one live, or go back to it, in huddle's view.
fn huddle(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let open = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.open_huddle(None, cx));
    design::icon_button(
        "chat-room-huddle",
        design::icon("headphones", ladder.icon),
        crate::huddles::label(chat.huddles.room.as_ref()),
        ladder,
        theme,
        open,
    )
    .busy(chat.opens_huddles_room())
}
