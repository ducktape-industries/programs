//! The Telegram window: the chat list beside the open chat when both fit,
//! one of them at a time when not, and the sign-in pages before either.
mod bubble;
mod chat;
mod list;
mod photo;
mod sign_in;
mod stickers;
mod swipe;
mod topics;

use crate::chats::{Peer, Seen};
use crate::{Telegram, login::Screen, words};
use view::design::Face;
use view::prelude::*;
use view::{Div, FontWeight};

const LIST_WIDTH: f32 = 360.;
const CHAT_KEEPS: f32 = 420.;
const HEAD_HEIGHT: Pixels = px(64.);
const DAY_MS: u64 = 86_400_000;

pub(crate) fn render(view: &Telegram, window: &Window, cx: &mut Context<Telegram>) -> AnyElement {
    let page = page(view, window, cx);
    let page = photo::over(view, page, window, cx);
    let below_the_chat_list = view.shown_photo().is_some()
        || view.picking_stickers()
        || view.account_menu.is_some()
        || view.forum.menu.is_some()
        || view.forum.editing.is_some()
        || (view.history.is_some() && !docked(view, window))
        || view.forum.open.is_some();
    let back = below_the_chat_list
        .then(|| cx.listener(|view: &mut Telegram, _: &BackEvent, _, cx| view.back(cx)));
    div()
        .id("telegram")
        .size_full()
        .when_some(back, |root, back| root.on_back(back))
        .child(page)
        .into_any_element()
}

fn page(view: &Telegram, window: &Window, cx: &mut Context<Telegram>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = design::ladder(window.touch());
    let touch = window.touch();
    let root = div()
        .size_full()
        .flex()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY);
    let locked = view
        .live
        .scope
        .as_ref()
        .is_none_or(|(_, signer)| signer.is_empty());
    if locked {
        return root
            .child(centred(lone_line(&view.status, &theme)))
            .into_any_element();
    }
    if !matches!(view.screen, Screen::Chats) {
        return root
            .child(sign_in::page(view, &ladder, &theme, cx))
            .into_any_element();
    }
    let depth_over_the_chat_list =
        u32::from(view.forum.open.is_some()) + u32::from(view.history.is_some());
    let root = root
        .id("telegram-pages")
        .when(touch && !docked(view, window), |root| {
            root.page_depth(depth_over_the_chat_list)
        });
    if let Some(forum) = view.forum.open.as_ref() {
        let both_fit = docked(view, window);
        let page = match (both_fit, view.history.as_ref()) {
            (true, history) => root
                .child(topics::rail(view, forum.peer, &theme, cx))
                .child(topics::pane(view, forum, true, touch, &ladder, &theme, cx))
                .child(match history {
                    Some(history) => chat::pane(view, history, false, touch, &ladder, &theme, cx),
                    None => div()
                        .flex_1()
                        .child(centred(lone_line(words::PICK_A_TOPIC, &theme))),
                }),
            (false, Some(history)) => {
                root.child(chat::pane(view, history, true, touch, &ladder, &theme, cx))
            }
            (false, None) => {
                root.child(topics::pane(view, forum, false, touch, &ladder, &theme, cx))
            }
        };
        let page = page
            .children(topics::sheet(view, &ladder, &theme, cx))
            .children(stickers::picker(view, window, &ladder, &theme, cx));
        return topics::with_menu(view, page.into_any_element(), &ladder, &theme, cx);
    }
    let both_fit = docked(view, window);
    let page = match (both_fit, view.history.as_ref()) {
        (true, Some(history)) => root
            .child(list::pane(view, true, touch, &ladder, &theme, cx))
            .child(chat::pane(view, history, false, touch, &ladder, &theme, cx)),
        (true, None) => root
            .child(list::pane(view, true, touch, &ladder, &theme, cx))
            .child(
                div()
                    .flex_1()
                    .child(centred(lone_line(words::PICK_A_CHAT, &theme))),
            ),
        (false, Some(history)) => {
            root.child(chat::pane(view, history, true, touch, &ladder, &theme, cx))
        }
        (false, None) => root.child(list::pane(view, false, touch, &ladder, &theme, cx)),
    };
    let page = page
        .children(stickers::picker(view, window, &ladder, &theme, cx))
        .children(swipe::delete_sheet(view, &ladder, &theme, cx));
    match view.account_menu {
        Some(at) => list::with_account_menu(view, page.into_any_element(), at, &ladder, &theme, cx),
        None => page.into_any_element(),
    }
}

fn docked(view: &Telegram, window: &Window) -> bool {
    let side = match view.forum.open {
        Some(_) => LIST_WIDTH + topics::RAIL_WIDTH,
        None => LIST_WIDTH,
    };
    let compact = design::width_class(window.viewport_size().width, window.rem_size())
        == design::WidthClass::Compact;
    !compact && design::docks(view.width, CHAT_KEEPS, side)
}

fn centred(inner: impl IntoElement) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(design::space::XL)
        .child(inner)
}

fn lone_line(text: &str, theme: &Theme) -> Div {
    div()
        .text_color(theme.muted)
        .text_size(px(13.5))
        .child(text.to_owned())
}

fn strips(view: &Telegram, theme: &Theme) -> Vec<Div> {
    let line = |text: String, ground: Hsla| {
        div()
            .mx(px(16.))
            .mb(px(8.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(10.))
            .bg(ground)
            .text_size(px(12.5))
            .child(text)
    };
    let failed = view.failed.clone().map(|why| line(why, theme.danger_soft));
    let connecting = (!view.live.ready).then(|| line(view.status.clone(), theme.warning_soft));
    let notice = view
        .notice
        .clone()
        .map(|notice| line(notice, theme.surface));
    [failed, connecting, notice].into_iter().flatten().collect()
}

fn connect_button(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<AnyElement> {
    let connection_can_be_started = !view.live.ready && view.live.bootstrap.is_none();
    connection_can_be_started.then(|| {
        design::button(
            "connect",
            words::CONNECT,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| view.connect(cx)),
        )
        .into_any_element()
    })
}

fn face(view: &Telegram, peer: Peer, size: impl Into<Face>, ring: Hsla, theme: &Theme) -> Div {
    let size = size.into();
    let side = size.side.0 * design::ROOT as f32;
    let name = view.peer_name(peer);
    let photo = design::avatar_with(&name, view.face(peer), size, theme)
        .text_color(theme.foreground)
        .font_weight(FontWeight::MEDIUM);
    let dot_side = (side * 0.26).round();
    let ring_width = (dot_side * 0.2).max(2.);
    let dot = match ring == theme.foreground {
        true => theme.background,
        false => theme.foreground,
    };
    div()
        .relative()
        .flex_none()
        .child(photo)
        .children(online(view, peer).then(|| {
            div()
                .absolute()
                .right(px(-1.))
                .bottom(px(-1.))
                .size(px(dot_side))
                .rounded_full()
                .bg(dot)
                .border(px(ring_width))
                .border_color(ring)
        }))
}

fn now(view: &Telegram) -> i32 {
    view.live.unix as i32
}

fn row_ground(selected: bool, theme: &Theme) -> Hsla {
    match selected {
        true => theme.surface_raised,
        false => theme.background,
    }
}

fn unread_badges(
    key: &str,
    mentions: bool,
    unread: u64,
    muted: bool,
    ladder: &design::Ladder,
    theme: &Theme,
) -> Div {
    let ink = match muted {
        true => theme.faint,
        false => theme.muted,
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .children(mentions.then(|| {
            design::badge(
                format!("{key}-mentions"),
                "@",
                ladder,
                theme.muted,
                theme.surface,
            )
        }))
        .children((unread > 0).then(|| {
            design::badge(
                format!("{key}-unread"),
                design::grouped(unread),
                ladder,
                ink,
                theme.surface,
            )
        }))
}

fn online(view: &Telegram, peer: Peer) -> bool {
    let seen = view
        .chats
        .profiles
        .get(&peer)
        .and_then(|profile| profile.seen);
    matches!(seen, Some(Seen::OnlineUntil(until)) if until > now(view))
}

fn status_line(view: &Telegram, peer: Peer) -> Option<String> {
    if let Some(typing) = typing_line(view, peer, true) {
        return Some(typing);
    }
    let profile = view.chats.profiles.get(&peer);
    match peer {
        Peer::User(_) => {
            let bot = profile.is_some_and(|profile| profile.bot);
            if bot {
                return Some(words::BOT.into());
            }
            Some(match profile.and_then(|profile| profile.seen)? {
                Seen::OnlineUntil(until) if until > now(view) => words::ONLINE.into(),
                Seen::OnlineUntil(at) | Seen::At(at) => words::last_seen(&when(view, at)),
                Seen::Recently => words::SEEN_RECENTLY.into(),
                Seen::LastWeek => words::SEEN_LAST_WEEK.into(),
                Seen::LastMonth => words::SEEN_LAST_MONTH.into(),
            })
        }
        Peer::Group(_) | Peer::Channel(_) => {
            let members = profile.and_then(|profile| profile.members)?;
            let online = profile.and_then(|profile| profile.online).unwrap_or(0);
            Some(words::members(members, online))
        }
    }
}

fn typing_line(view: &Telegram, chat: Peer, named: bool) -> Option<String> {
    let typing = view.chats.typing.get(&chat)?;
    let first = typing.iter().next()?;
    let one_to_one = matches!(chat, Peer::User(_));
    match (one_to_one, named) {
        (true, _) | (false, false) => Some(words::TYPING.into()),
        (false, true) => Some(words::is_typing(&view.peer_name(*first))),
    }
}

fn days_before_now(view: &Telegram, date: i32) -> u64 {
    let now = design::local(view.live.unix.max(0) as u64 * 1000) / DAY_MS;
    let then = design::local(date.max(0) as u64 * 1000) / DAY_MS;
    now.saturating_sub(then)
}

fn when(view: &Telegram, date: i32) -> String {
    let millis = date.max(0) as u64 * 1000;
    match days_before_now(view, date) {
        0 => design::clock(millis),
        1 => words::YESTERDAY.into(),
        2..7 => weekday(millis),
        _ => day_label(millis),
    }
}

fn weekday(millis: u64) -> String {
    let days_since_thursday_first_of_1970 = design::local(millis) / DAY_MS;
    words::WEEKDAYS[(days_since_thursday_first_of_1970 % 7) as usize].to_owned()
}

fn clock(date: i32) -> String {
    design::clock(date.max(0) as u64 * 1000)
}

fn day_label(millis: u64) -> String {
    let day = design::day(millis);
    day.rsplit_once(' ')
        .map_or(day.clone(), |(day_and_month, _)| day_and_month.to_owned())
}
