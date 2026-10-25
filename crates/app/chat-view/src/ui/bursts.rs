//! Shared disclosure and honest result text for a program burst.
use view::design::Ladder;
use view::prelude::*;

use crate::bursts::Burst;
use crate::{Chat, Pane};

pub(crate) fn row(
    pane: Pane,
    burst: Burst,
    original: Option<AnyElement>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = burst.id.clone();
    let click = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.toggle_burst(pane, &id, cx);
    });
    let label = crate::words::program_burst(&burst.program, burst.count, burst.expanded);
    let button = design::button(
        format!("chat-burst-{}-toggle", burst.id),
        label,
        ladder,
        theme,
        click,
    );
    let results = (!burst.expanded).then(|| {
        div()
            .id(format!("chat-burst-{}-results", burst.id))
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .children(burst.results.iter().map(|message| {
                let failed = message.blocks.iter().any(|block| {
                    matches!(block,
                    chat::Block::Notice(notice) if notice.status == chat::message::Status::Failed)
                });
                div()
                    .id(format!("chat-burst-result-{}", message.id))
                    .text_type(ladder.secondary)
                    .text_color(if failed {
                        theme.danger
                    } else {
                        theme.foreground
                    })
                    .child(message.body.clone())
            }))
    });
    div()
        .id(format!("chat-burst-{}", burst.id))
        .role(Role::Group)
        .aria_expanded(burst.expanded)
        .w_full()
        .flex()
        .flex_col()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .gap(design::space::SM)
        .child(button)
        .children(results)
        .children(original)
        .into_any_element()
}
