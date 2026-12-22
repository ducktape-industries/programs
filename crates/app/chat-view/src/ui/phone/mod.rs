//! The phone's chat: the Expo app's chat stack, one screen at a time, chosen
//! at the view's root by `window.touch()`, on [`design::TOUCH`]. Writes nothing itself: Back pops
//! the stack through [`Chat::back`] on a page chat pushed, and is the window's on a page landed on.
use view::prelude::*;

use crate::words;
use crate::{Chat, Page};
use view::design::Ladder;

mod browse;
mod details;
mod dm_pick;
mod new;
mod parts;
mod room;
mod rooms;
mod search;
mod thread;

pub fn render(chat: &Chat, cx: &mut Context<Chat>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::TOUCH;
    let page = page(chat);
    let sheet = details::sheet(chat, cx, &theme, ladder)
        .or_else(|| crate::settings::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::policies::sheet(chat, cx, ladder, &theme));
    let pops = chat.visits.pops(chat.pages().depth());
    let own_back = pops && !matches!(page, Page::Rooms | Page::Inbox);
    let back = (own_back || sheet.is_some()).then(|| {
        cx.listener(|chat, _: &BackEvent, _window, cx| {
            chat.back(cx);
            cx.notify();
        })
    });
    let placed = cx.listener(|chat, bounds: &Bounds<Pixels>, _window, cx| {
        if chat.layout.placed(bounds.into()) {
            cx.notify();
        }
    });
    let screen = div()
        .id("chat-root")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .role(Role::Group)
        .aria_label(words::CHAT)
        .child(screen(chat, page, cx, &theme, ladder))
        .children(covered(chat, page, cx, &theme, ladder))
        .children(sheet)
        .child(
            sensor("chat-pane", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed),
        )
        .into_any_element();
    let fits = matches!(page, Page::Room) && chat.inline;
    div()
        .id("chat")
        .when(fits, |root| root.w_full())
        .when(!fits, |root| root.size_full())
        .when_some(back, |root, back| root.on_back(back))
        .child(screen)
        .into_any_element()
}

fn page(chat: &Chat) -> Page {
    match chat.session.connected {
        true => *chat.pages().top(),
        false => Page::Rooms,
    }
}

fn back_tap(
    cx: &mut Context<Chat>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.step_back(cx);
        cx.notify();
    })
}

fn screen(
    chat: &Chat,
    page: Page,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let back = back_tap(cx);
    match (page, &chat.room) {
        (Page::Room, Some(room)) => room::screen(chat, room, back, cx, theme, ladder),
        (Page::Thread, Some(room)) => thread::screen(chat, room, back, cx, theme, ladder),
        (Page::Details, Some(room)) => details::screen(chat, room, back, cx, theme, ladder),
        (Page::New, _) => new::screen(chat, back, cx, theme, ladder),
        (Page::Browse, _) => browse::screen(chat, back, cx, theme, ladder),
        (Page::NewMessage, _) => dm_pick::screen(chat, back, cx, theme, ladder),
        (Page::Search, _) => search::screen(chat, back, cx, theme, ladder),
        (Page::Inbox, _) => match &chat.inbox {
            Some(inbox) => inbox.clone().into_any_element(),
            None => rooms::screen(chat, cx, theme, ladder),
        },
        _ => rooms::screen(chat, cx, theme, ladder),
    }
}

fn covered(
    chat: &Chat,
    top: Page,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let pages = chat.pages();
    let stacked = |page: Page| pages.iter().any(|held| *held == page);
    let mut covered: Vec<AnyElement> = Vec::new();
    if !stacked(Page::Room) {
        covered.extend(chat.room_out_of_sight("chat-room-page", cx));
    }
    if !stacked(Page::Thread) {
        let kept = chat.thread_out_of_sight("chat-thread-page", cx);
        covered.extend(kept.map(|page| div().hidden().child(page).into_any_element()));
    }
    let Some(room) = &chat.room else {
        return covered;
    };
    for page in pages.iter().take_while(|page| **page != top) {
        let drawn = match page {
            Page::Room => room::screen(chat, room, back_tap(cx), cx, theme, ladder),
            Page::Thread => thread::screen(chat, room, back_tap(cx), cx, theme, ladder),
            Page::Rooms
            | Page::Search
            | Page::New
            | Page::NewMessage
            | Page::Browse
            | Page::Inbox
            | Page::Details => continue,
        };
        covered.push(div().hidden().child(drawn).into_any_element());
    }
    covered
}
