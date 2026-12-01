//! Shared compact disclosure for a program burst.
use view::design::Ladder;
use view::prelude::*;

use crate::bursts::Burst;
use crate::{Conversation, Pane};

pub(crate) fn row(
    pane: Pane,
    burst: Burst,
    original: Option<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = burst.id.clone();
    let click = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.toggle_burst(pane, &id, cx);
    });
    let label =
        crate::words::program_burst(&burst.program, burst.count, burst.failures, burst.expanded);
    let button = design::button(
        format!("chat-burst-{}-toggle", burst.id),
        label,
        ladder,
        theme,
        click,
    )
    .kind(design::Kind::Quiet)
    .small();
    let disclosure = div()
        .flex()
        .items_start()
        .px(design::space::BLOCK)
        .child(button);
    div()
        .id(format!("chat-burst-{}", burst.id))
        .role(Role::Group)
        .aria_expanded(burst.expanded)
        .w_full()
        .flex()
        .flex_col()
        .child(disclosure)
        .children(original)
        .into_any_element()
}
