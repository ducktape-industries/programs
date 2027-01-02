//! Browse channels, a page of its own: the search, then the channels open to every poster
//! (`ui::browse::list`), each joined or left in place and opened from its name.
use view::prelude::*;

use crate::Chat;
use crate::words;
use view::design::Ladder;

pub(super) fn screen(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(input) = crate::ui::browse::input(chat) else {
        return div().into_any_element();
    };
    design::page(
        "chat-browse-page",
        words::BROWSE_CHANNELS,
        design::Nav::back(chat.pages(cx).depth(), back),
        ladder,
        theme,
    )
    .child(
        div()
            .flex_none()
            .p(design::space::BLOCK)
            .child(design::field(input, ladder, theme).lead("search")),
    )
    .child(
        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .px(design::space::BLOCK)
            .child(crate::ui::browse::list(chat, cx, theme, ladder)),
    )
    .into_any_element()
}
