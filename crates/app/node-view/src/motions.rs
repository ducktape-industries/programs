//! The vote on the sheet, for a reader who votes: what a press asks first where it brings the last vote
//! or leaves a network that stops with one computer away, that it is being sent, and what the last vote
//! did. `render` reads the state and changes nothing; presses land in `voting.rs`.
use valset_contract::Motion;
use view::design::Kind;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::Nodes;
use view::design::Ladder;

/// Wide enough that on a phone the presses go under the words, both on one line.
const WORDS: Rems = design::rem(240.);

/// What the press does as it is sent, if it does anything at once, and the word on it.
fn does(view: &Nodes) -> (Option<&'static str>, &'static str) {
    let mut asked = view.voting.confirming.iter().map(|asked| &asked.motion);
    let last = asked.find(|motion| view.voting.completes(motion));
    match last {
        Some(Motion::Promote { .. }) => (Some(say!(your_vote_is_last_one)), say!(vote)),
        Some(_) => (
            Some(say!(your_vote_reaches_quorum_this)),
            say!(vote_and_enact),
        ),
        None => (None, say!(vote)),
    }
}

pub(crate) fn confirm(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    if view.voting.confirming.is_empty() {
        return None;
    }
    let confirming = view.voting.confirming.iter();
    let warns = confirming
        .clone()
        .filter_map(|asked| view.stops_after(&asked.motion));
    let asked = confirming.map(|asked| {
        div()
            .font_weight(view::FontWeight::MEDIUM)
            .child(asked.words.clone())
    });
    let (does, yes_word) = does(view);
    let does = does.map(str::to_owned);
    let says = warns
        .chain(does)
        .map(|says| div().text_size(design::text::SECONDARY).child(says));
    let yes = cx.listener(|view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.confirm(cx);
        window.focus(view.voting.asked_by.clone());
    });
    let no = cx.listener(|view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.hold(cx);
        window.focus(view.voting.asked_by.clone());
    });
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
                design::room(design::alerted(div().id("nodes-confirm-asks")), WORDS)
                    .flex()
                    .flex_col()
                    .gap(design::space::XXS)
                    .children(asked)
                    .children(says),
            )
            .child(
                div()
                    .flex()
                    .gap(design::space::SM)
                    .child(
                        design::button("nodes-confirm-yes", yes_word, ladder, theme, yes)
                            .kind(Kind::Primary),
                    )
                    .child(
                        design::button("nodes-confirm-no", say!(not_now), ladder, theme, no)
                            .kind(Kind::Outline),
                    ),
            ),
    )
}

pub(crate) fn sending(view: &Nodes, theme: &Theme) -> Option<Div> {
    view.voting.sends().then(|| {
        let line = design::under_way("nodes-voting", say!(sending_your_vote), theme)
            .px(design::space::BLOCK)
            .min_h(design::size::CONTROL)
            .bg(theme.surface);
        design::passes_over_content("nodes-voting-over", line, theme)
    })
}

pub(crate) fn outcome(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let outcome = view.voting.outcome.as_ref()?;
    let line = div().id("nodes-outcome-words").flex_1().min_w_0();
    let (line, color, background) = match outcome {
        Ok(text) => (
            design::announced(line).child(text.clone()),
            theme.foreground,
            theme.surface,
        ),
        Err(text) => (
            design::alerted(line).child(text.clone()),
            theme.danger,
            theme.danger_soft,
        ),
    };
    let (Ok(said) | Err(said)) = outcome.clone();
    let dismiss = cx.listener(|view: &mut Nodes, _: &(), _, cx| view.dismiss_outcome(cx));
    let outcome = |put_away: design::PutAway| {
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
            .child(line)
            .child(design::icon_button(
                "nodes-outcome-dismiss",
                design::icon("x", ladder.icon),
                say!(dismiss),
                ladder,
                theme,
                put_away,
            ))
    };
    let id = "nodes-outcome-over";
    Some(design::goes_over_content(id, said, theme, dismiss, outcome))
}
