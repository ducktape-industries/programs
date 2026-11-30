//! The phone's chat: the Expo app's chat stack, one screen at a time, chosen
//! at the view's root by `window.touch()`, on [`design::TOUCH`]. Writes
//! nothing itself: Back pops the stack through [`Chat::back`].
use view::prelude::*;

use crate::words;
use crate::{Chat, Page};
use view::design::Ladder;

mod actions;
mod browse;
mod composer;
mod details;
mod dm_pick;
mod message;
mod new;
mod parts;
mod picker;
pub(crate) mod rich;
mod room;
mod rooms;
mod search;
mod thread;
pub(crate) use thread::body as thread_body;
mod timeline;

pub fn render(chat: &Chat, cx: &mut Context<Chat>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::TOUCH;
    let page = page(chat);
    let sheet = crate::ui::armored::sheet(chat, cx, &theme, ladder)
        .or_else(|| crate::ui::emoji_add::sheet(chat, cx, &theme, ladder))
        .or_else(|| actions::sheet(chat, cx, &theme, ladder))
        .or_else(|| actions::reactors(chat, cx, &theme, ladder))
        .or_else(|| picker::sheet(chat, cx, &theme, ladder))
        .or_else(|| details::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::settings::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::peek::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::policies::sheet(chat, cx, ladder, &theme));
    let confirm = actions::confirm(chat, cx, &theme, ladder);
    let own_back = !matches!(page, Page::Rooms | Page::Inbox);
    let back = (own_back || sheet.is_some() || confirm.is_some()).then(|| {
        cx.listener(|chat, _: &BackEvent, _window, cx| {
            chat.back(cx);
            cx.notify();
        })
    });
    let placed = cx.listener(|chat, bounds: &Bounds<Pixels>, _window, cx| {
        chat.layout.placed(bounds.into());
        cx.notify();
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
        .children(sheet)
        .child(
            sensor("chat-pane", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed),
        )
        .into_any_element();
    let screen = actions::with_confirm(screen, confirm, cx, &theme);
    let screen = crate::ui::attachment::over(chat, screen, cx, &theme, ladder);
    let fits = matches!(page, Page::Room) && chat.fits_content();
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

fn screen(
    chat: &Chat,
    page: Page,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let back = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.back(cx);
        cx.notify();
    });
    match (page, &chat.room) {
        (Page::Room, Some(room)) => room::screen(chat, room, back, cx, theme, ladder),
        (Page::Thread, Some(room)) => thread::screen(chat, room, back, cx, theme, ladder),
        (Page::Details, Some(room)) => details::screen(chat, room, back, cx, theme, ladder),
        (Page::New, _) => new::screen(chat, back, cx, theme, ladder),
        (Page::Browse, _) => browse::screen(chat, back, cx, theme, ladder),
        (Page::NewMessage, _) => dm_pick::screen(chat, back, cx, theme, ladder),
        (Page::Search, _) => search::screen(chat, back, cx, theme, ladder),
        (Page::Exit, _) => match &chat.exit {
            Some(exit) => {
                let depth = chat.pages().depth();
                crate::ui::exit::page(chat, exit, depth, back, cx, theme, ladder)
            }
            None => rooms::screen(chat, cx, theme, ladder),
        },
        (Page::Inbox, _) => match &chat.inbox {
            Some(inbox) => inbox.clone().into_any_element(),
            None => rooms::screen(chat, cx, theme, ladder),
        },
        _ => rooms::screen(chat, cx, theme, ladder),
    }
}
