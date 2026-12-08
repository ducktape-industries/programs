//! A room (Expo `app/(tabs)/chat/[channel]/index.tsx`, boards 20-22): its title row (a channel's
//! `#name` over its members and policy, a direct room's person), whose info button opens the room's
//! details; under it the room's notice, the timeline, and the composer or the strip saying why not.
use view::prelude::*;

use super::{composer, parts, timeline};
use crate::composer::Target;
use crate::words;
use crate::{Chat, Pane, Room};
use view::design::Ladder;

fn back_nav(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> design::Nav {
    let depth = chat.pages().depth();
    match chat.back_label() {
        Some(to) => design::Nav::back_to(depth, to, back),
        None => design::Nav::back(depth, back),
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
    if chat.inline_post().is_some() {
        return div()
            .id("chat-room-post")
            .w_full()
            .flex()
            .flex_col()
            .child(timeline::list(chat, Pane::Timeline, cx, theme, ladder))
            .into_any_element();
    }
    if !crate::place::is_room(&room.id) {
        let post = Target::Post {
            channel: room.id.clone(),
            thread: None,
        };
        let hint = chat.composer_hint(room);
        let fits = chat.fits_content();
        let band = composer::band(chat, Pane::Timeline, post, &hint, cx, theme, ladder);
        let placed = crate::ui::room::composer_placed(cx);
        let band = sensor("chat-room-composer", band).on_bounds(placed);
        let place = div()
            .id("chat-room-place")
            .flex()
            .flex_col()
            .when(fits, |place| place.w_full())
            .when(!fits, |place| place.size_full())
            .child(timeline::list(chat, Pane::Timeline, cx, theme, ladder))
            .child(band)
            .into_any_element();
        if chat.framed {
            return place;
        }
        return design::page(
            "chat-room-page",
            chat.room_name(&room.id),
            back_nav(chat, back),
            ladder,
            theme,
        )
        .child(place)
        .into_any_element();
    }
    let page = design::page(
        "chat-room-page",
        chat.room_name(&room.id),
        back_nav(chat, back),
        ladder,
        theme,
    );
    let page = match chat.huddles.runs() {
        true => page.trailing(huddle(chat, cx, theme, ladder)),
        false => page,
    };
    let page = page.trailing(info(chat, cx, theme, ladder));
    let picture = chat.dm_peer_picture(cx);
    let page = match chat.dm_peer() {
        Some((peer, agent)) => page.leading(
            parts::face(&peer, agent, picture, ladder.avatar_inline, theme).id("chat-room-avatar"),
        ),
        None => match caption(chat, room) {
            Some(caption) => page.caption(caption),
            None => page,
        },
    };
    page.children(parts::names_notice(chat, theme, ladder))
        .children(chat.huddles.room.as_ref().map(|placed| {
            div()
                .id("chat-room-huddle-live")
                .px(design::space::BLOCK)
                .text_size(design::text::SECONDARY)
                .text_color(theme.success)
                .child(words::huddle_live(placed.joined))
        }))
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(parts::confirmation(chat, cx, theme, ladder))
        .children(crate::ui::widget::line(chat, theme, ladder))
        .children(crate::sealing::header_line(chat).map(|line| {
            div()
                .id("chat-room-seal")
                .px(design::space::BLOCK)
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(line)
        }))
        .children(crate::ui::widget::pinned(chat, cx, theme, ladder))
        .children(crate::ui::filters::chips(chat, cx, theme, ladder))
        .child(timeline::list(chat, Pane::Timeline, cx, theme, ladder))
        .children(
            crate::ui::rules::line(chat, cx, theme, ladder)
                .map(|line| div().px(design::space::BLOCK).child(line)),
        )
        .child(composer::band(
            chat,
            Pane::Timeline,
            Target::Post {
                channel: room.id.clone(),
                thread: None,
            },
            &chat.composer_hint(room),
            cx,
            theme,
            ladder,
        ))
        .into_any_element()
}

fn caption(chat: &Chat, room: &Room) -> Option<String> {
    let channel = &chat.info(&room.id)?.channel;
    let policy = words::policy(channel);
    let seated = room.members.ready().map_or(0, Vec::len);
    Some(match seated {
        0 => policy.to_owned(),
        seated => format!(
            "{} · {policy}",
            design::plural(seated as u64, "member", "members")
        ),
    })
}

fn info(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let glyph = design::icon("info", ladder.icon);
    let label = match chat::is_direct(&chat.room_id()) {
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

/// The room's huddle: start one, or join the one live, in huddle's view.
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
}
