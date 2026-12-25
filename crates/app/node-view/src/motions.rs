//! The vote on the sheet, for a reader who votes: what a press about to enact asks first, and what
//! the last vote did. `render` reads the state and changes nothing; presses land in `voting.rs`.
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Nodes, words};
use view::design::Ladder;

pub(crate) fn confirm(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    if view.voting.confirming.is_empty() {
        return None;
    }
    let asked = view.voting.confirming.iter().map(|asked| {
        div()
            .font_weight(view::FontWeight::MEDIUM)
            .child(asked.words.clone())
    });
    let yes = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.confirm(cx));
    let no = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.hold(cx));
    Some(
        div()
            .id("nodes-confirm")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .p(design::space::MD)
            .border_1()
            .border_color(theme.warning)
            .bg(theme.warning_soft)
            .child(
                div()
                    .flex_1()
                    .min_w(px(240.))
                    .flex()
                    .flex_col()
                    .gap(design::space::XXS)
                    .children(asked)
                    .child(
                        div()
                            .text_size(design::text::SECONDARY)
                            .child(words::ENACTS_NOW),
                    ),
            )
            .child(
                design::button(
                    "nodes-confirm-yes",
                    words::VOTE_AND_ENACT,
                    ladder,
                    theme,
                    yes,
                )
                .kind(Kind::Primary),
            )
            .child(
                design::button("nodes-confirm-no", words::NOT_NOW, ladder, theme, no)
                    .kind(Kind::Outline),
            ),
    )
}

pub(crate) fn outcome(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let outcome = view.voting.outcome.as_ref()?;
    let (text, color, background) = match outcome {
        Ok(text) => (text.clone(), theme.foreground, theme.surface),
        Err(text) => (text.clone(), theme.danger, theme.danger_soft),
    };
    let dismiss = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.dismiss_outcome(cx));
    Some(
        div()
            .id("nodes-outcome")
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .min_h(design::size::CONTROL)
            .bg(background)
            .text_color(color)
            .text_size(design::text::SECONDARY)
            .child(div().flex_1().child(text))
            .child(design::icon_button(
                "nodes-outcome-dismiss",
                design::icon("x", ladder.icon),
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}
