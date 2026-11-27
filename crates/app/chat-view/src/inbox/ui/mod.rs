//! The Inbox under a pointer, and the page the phone draws alike: the reader's saved messages.
pub(crate) mod phone;
pub(crate) mod saved;

use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::inbox::Inbox;
use crate::inbox::words;

pub(crate) fn render(desk: &Inbox, cx: &mut Context<Inbox>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let back = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(crate::inbox::Moved::Closed));
    let shown = list_page(desk, design::Nav::back(1, back), cx, &theme, ladder);
    let shown = saved::over(desk, shown, cx, &theme, ladder);
    div()
        .id("desk-view")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(shown)
}

pub(crate) fn list_page(
    desk: &Inbox,
    nav: design::Nav,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let page = design::page("desk-saved", words::DESK, nav, ladder, theme);
    page.child(saved::list(desk, cx, theme, ladder))
        .into_any_element()
}

pub(crate) fn face(
    name: &str,
    agent: bool,
    picture: Option<std::sync::Arc<view::Image>>,
    size: design::Face,
    theme: &Theme,
) -> Div {
    match agent {
        true => design::agent_avatar(name, picture, size, theme),
        false => design::avatar_with(name, picture, size, theme),
    }
}
