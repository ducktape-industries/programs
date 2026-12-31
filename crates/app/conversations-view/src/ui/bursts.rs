//! A program's consecutive posts behind one button, in both layouts.
use view::design::{Ladder, space};
use view::prelude::*;

use crate::bursts::Burst;
use crate::in_place::toggles;
use crate::{Conversation, Pane, words};

pub(crate) fn said(burst: &Burst) -> String {
    words::program_burst(&burst.program, burst.count, burst.failures, burst.expanded)
}

pub(crate) fn row(
    pane: Pane,
    burst: Burst,
    original: Option<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = burst.id.clone();
    let click = toggles(move |chat, cx| chat.toggle_burst(pane, &id, cx), cx);
    let label = said(&burst);
    let toggle = format!("chat-burst-{}-toggle", burst.id);
    let button = design::button(toggle, label, ladder, theme, click)
        .kind(design::Kind::Quiet)
        .small();
    let disclosure = div().flex().items_start().px(space::BLOCK).child(button);
    div()
        .id(format!("chat-burst-{}", burst.id))
        .role(Role::Group)
        .aria_expanded(burst.expanded)
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(disclosure)
        .children(original)
        .into_any_element()
}
