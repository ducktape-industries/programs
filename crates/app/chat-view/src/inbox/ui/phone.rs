//! The Inbox on a phone: the reader's saved messages as a page over Chat's rooms.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::inbox::{Inbox, Moved};

pub(crate) fn render(desk: &Inbox, ladder: &Ladder, cx: &mut Context<Inbox>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let back = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Moved::Closed));
    let shown = super::list_page(desk, design::Nav::back(1, back), cx, &theme, ladder);
    div()
        .id("desk-view")
        .relative()
        .child(super::saved::told(desk, cx))
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .on_back(cx.listener(|_, _: &BackEvent, _, cx| cx.emit(Moved::Closed)))
        .child(shown)
}
