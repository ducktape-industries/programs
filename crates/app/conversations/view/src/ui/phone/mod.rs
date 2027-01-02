//! The phone's conversation, on the pane's ladder, chosen at the view's root by
//! `window.touch()`: the open conversation and the sheets over it. Back lets go
//! of the sheet on top through [`Conversation::back`].
use view::prelude::*;

use super::Back;
use crate::Conversation;
use crate::words;
use view::design::Ladder;

mod actions;
mod card;
mod composer;
mod field;
mod full;
pub(crate) mod lifted;
mod message;
mod parts;
mod picker;
pub(crate) mod rich;
mod room;
mod select;
mod thread;
pub(crate) use composer::written;
pub(crate) use thread::{body as thread_body, replies as thread_replies};
mod timeline;

pub(crate) fn render(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
) -> (AnyElement, Option<Back>) {
    let theme = crate::ui::floating::theme(chat, cx.global::<Theme>());
    let ladder = &chat.layout.ladder;
    let sheet = crate::ui::emoji_add::sheet(chat, cx, &theme, ladder)
        .or_else(|| actions::reactors(chat, cx, &theme, ladder))
        .or_else(|| select::sheet(chat, cx, &theme, ladder))
        .or_else(|| card::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::ui::proof::sheet(chat, cx, &theme, ladder))
        .or_else(|| picker::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::ui::picking::sheet(chat, cx, &theme, ladder))
        .or_else(|| crate::policies::sheet(chat, ladder, &theme));
    let confirm = actions::confirm(chat, cx, &theme, ladder);
    let is_asking = chat.trust_held().get().is_open();
    let asks = sheet.is_some() || confirm.is_some();
    let over = chat.lifts_any() || chat.enlarged.is_some();
    let open = asks || over || is_asking;
    let back = open.then(|| -> Back {
        Box::new(cx.listener(|chat, _: &BackEvent, _window, cx| {
            let is_asking = chat.trust_held().get().is_open();
            match is_asking {
                true => chat.trust_held().update(cx, trust_view::Trust::close),
                false => chat.back(cx),
            }
            cx.notify();
        }))
    });
    let screen = div()
        .id("chat-root")
        .relative()
        .map(|root| chat.frame_box(root))
        .flex()
        .flex_col()
        .when(!chat.floats, |root| root.bg(theme.background))
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .role(Role::Group)
        .aria_label(words::CHAT)
        .child(screen(chat, cx, &theme, ladder))
        .children(sheet)
        .children(crate::ui::voice::pieces(chat, cx))
        .children(crate::heard::told_of_the_room(chat, cx))
        .children(trust_view::told(chat.trust_held(), cx))
        .into_any_element();
    let screen = lifted::over(chat, screen, cx, &theme, ladder);
    let screen = actions::with_confirm(chat, screen, confirm, cx, &theme);
    let screen = crate::ui::attachment::over(chat, screen, cx, &theme, ladder);
    let screen = crate::trust::over(chat, screen, ladder, &theme, cx);
    let screen = div()
        .id("chat")
        .role(Role::Group)
        .aria_label(words::CHAT)
        .when(
            chat.files_held().tells(|files| files.awaits_video()),
            |root| {
                root.capture_any_mouse_down(cx.listener(|chat, _: &MouseDownEvent, _, cx| {
                    chat.files_held()
                        .update(cx, crate::attach::files::Files::leave_video_tap);
                }))
                .capture_key_down(cx.listener(
                    |chat, _: &KeyDownEvent, _, cx| {
                        chat.files_held()
                            .update(cx, crate::attach::files::Files::leave_video_tap);
                    },
                ))
            },
        )
        .map(|root| chat.frame_box(root))
        .child(screen);
    (screen.into_any_element(), back)
}

fn screen(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match &chat.room {
        Some(room) => room::screen(chat, room, cx, theme, ladder),
        None => crate::ui::no_room(chat, cx, theme, ladder),
    }
}
