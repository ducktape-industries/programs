//! The phone's conversation, on [`design::TOUCH`], chosen at the view's root by
//! `window.touch()`: the open conversation and the sheets over it. Back lets go
//! of the sheet on top through [`Chat::back`].
use view::prelude::*;

use crate::Conversation;
use crate::words;
use view::design::Ladder;

mod actions;
mod composer;
mod message;
mod parts;
mod picker;
pub(crate) mod rich;
mod room;
mod thread;
pub(crate) use thread::{body as thread_body, replies as thread_replies};
mod timeline;

pub fn render(chat: &Conversation, cx: &mut Context<Conversation>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::TOUCH;
    let sheet = crate::ui::emoji_add::sheet(chat, cx, &theme, ladder)
        .or_else(|| actions::sheet(chat, cx, &theme, ladder))
        .or_else(|| actions::reactors(chat, cx, &theme, ladder))
        .or_else(|| picker::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::peek::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::policies::sheet(chat, cx, ladder, &theme));
    let confirm = actions::confirm(chat, cx, &theme, ladder);
    let back = (sheet.is_some() || confirm.is_some()).then(|| {
        cx.listener(|chat, _: &BackEvent, _window, cx| {
            chat.back();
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
        .child(screen(chat, cx, &theme, ladder))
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
    let fits = chat.room.is_some() && chat.fits_content();
    div()
        .id("chat")
        .when(fits, |root| root.w_full())
        .when(!fits, |root| root.size_full())
        .when_some(back, |root, back| root.on_back(back))
        .child(screen)
        .into_any_element()
}

fn screen(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match &chat.room {
        Some(room) => room::screen(chat, room, cx, theme, ladder),
        None => design::empty_state(
            "chat-no-conversation",
            "messages-square",
            words::NO_CONVERSATION,
            words::OPEN_A_CONVERSATION,
            ladder,
            theme,
        )
        .into_any_element(),
    }
}
