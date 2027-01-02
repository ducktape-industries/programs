//! On the page of a resident, for a reader who votes: that it needs no vote while fewer computers could
//! validate than are enough; else what its own node said of it, or why a vote for it is refused; and once
//! the votes are in, that its computer is waited for.
use validators_role::Motion;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};
use vote_view::ui::WAITS_FOR_ITS_COMPUTER;

use super::peer;
use crate::candidates::Candidates;
use crate::queries::{Node, Seating};
use crate::voting::Act;
use crate::{Nodes, words};

fn line(says: String, theme: &Theme) -> Stateful<Div> {
    design::announced(design::quiet(says, theme).id("nodes-seat"))
}

pub(super) fn says(seating: &Seating, theme: &Theme) -> Option<Stateful<Div>> {
    let refused = seating.refused.as_deref().map(words::refused);
    let says = refused.or_else(|| words::follows(seating))?;
    Some(line(says, theme))
}

pub(super) fn needs_no_vote(
    view: &Nodes,
    node: &Node,
    stands: &Candidates,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let refused = node.seating.as_ref();
    let refused = refused.and_then(|seating| seating.refused.as_deref());
    let does = match refused {
        Some(why) => line(words::refused(why), theme).into_any_element(),
        None => {
            let press = peer::press(Act::Promote, say!(promote_anyway), node, ladder, theme, cx)
                .kind(Kind::Quiet)
                .flush()
                .enabled(view.voting.pressable());
            div().flex().child(press).into_any_element()
        }
    };
    let says = div()
        .id("nodes-needs-no-vote")
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(design::quiet(words::KEEPS_A_FULL_COPY, theme))
        .child(design::quiet(words::needs_no_vote(stands), theme));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .child(design::announced(says))
        .child(does)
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
