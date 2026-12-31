//! An op that has sent or put up a text in its signer's name: what follows from it, the text as whoever gets
//! it will see it with what changed in it marked, and what else is signed.
use view::design::{Inking, Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::describe::{Fact, Sent};

/// The sheet of an op, under its title.
pub(crate) fn sheet(sent: &Sent, facts: Div, ladder: &Ladder, theme: &Theme) -> Div {
    let follows = sent.follows.iter();
    let follows = follows.map(|line| div().child(line.clone()));
    let follows = div()
        .id("approval-op-follows")
        .flex()
        .flex_col()
        .gap(space::XXS)
        .text_color(theme.muted)
        .children(follows);
    let label = div()
        .pt(space::SM)
        .font_weight(FontWeight::MEDIUM)
        .child(sent.label.clone());
    let has = |inking| sent.paper.has(inking);
    let examples = sent.examples.as_deref();
    let means = [
        (Inking::New, has(Inking::New).then_some(say!(new_words))),
        (Inking::Gone, has(Inking::Gone).then_some(say!(words_gone))),
        (Inking::Example, examples.filter(|_| has(Inking::Example))),
    ];
    let means = means.map(|(inking, said)| Some((inking, said?)));
    let is_marked = means.iter().any(Option::is_some);
    let legend = design::paper_legend(means.into_iter().flatten(), ladder, theme);
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .pt(space::XS)
        .child(follows)
        .child(label)
        .child(design::paper(
            "approval-op-sheet",
            &sent.paper,
            ladder,
            theme,
        ))
        .when(is_marked, |sheet| {
            sheet.child(legend.id("approval-op-legend"))
        })
        .child(facts)
}

/// What is signed beside the text, a row each.
pub(crate) fn rows(
    facts: &[Fact],
    mut value: impl FnMut(usize, &Fact) -> AnyElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let labels = facts.iter().map(|fact| fact.label.as_str());
    let labels = design::labels_width(labels, ladder);
    let each = facts.iter().enumerate().map(|(at, fact)| {
        let label = div()
            .flex_none()
            .text_color(theme.muted)
            .when(!ladder.narrow, |label| label.w(labels))
            .child(fact.label.clone());
        let row = div()
            .id(format!("approval-op-field-{at}"))
            .py(space::SM)
            .border_t_1()
            .border_color(theme.border)
            .flex();
        let row = match ladder.narrow {
            true => row.flex_col().gap(space::XXS),
            false => row.gap(space::LG),
        };
        row.child(label)
            .child(div().flex_1().min_w_0().child(value(at, fact)))
    });
    div().flex().flex_col().children(each.collect::<Vec<_>>())
}
