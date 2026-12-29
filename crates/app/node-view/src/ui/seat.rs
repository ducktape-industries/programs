//! On the page of a resident, for a reader who votes: what its own node said of it, or why a vote for it
//! is refused, and once the votes are in, that its computer is waited for.
use valset_contract::{Motion, Seating};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::ui::WAITS_FOR_ITS_COMPUTER;

use crate::{Nodes, words};

pub(super) fn says(seating: &Seating, theme: &Theme) -> Option<Stateful<Div>> {
    let refused = seating.refused.as_deref().map(design::clause);
    let refused = refused.map(|why| format!("{}.", design::capital(why)));
    let says = refused.or_else(|| words::follows(seating))?;
    let line = design::quiet(says, theme).id("nodes-seat");
    Some(design::announced(line))
}

pub(super) fn waits(
    view: &Nodes,
    motion: Motion,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let line = design::quiet(WAITS_FOR_ITS_COMPUTER, theme).id("nodes-seat");
    let takes_back = view.voting.voted_for(&motion).then(|| {
        let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
            view.take_back(motion.clone(), cx);
        });
        let press = design::button(
            "nodes-take-back",
            say!(take_back_my_vote),
            ladder,
            theme,
            press,
        )
        .kind(Kind::Outline)
        .small()
        .enabled(view.voting.pressable());
        div().flex().child(press)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .child(design::announced(line))
        .children(takes_back)
}
