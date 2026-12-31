//! The line a record hangs on. Who or what called an agent, what it did then and what it answered
//! each stand beside a mark, and one thin line joins the marks of a turn, so what set the agent off
//! leads down to what came of it, and a turn that ends on nothing is seen to.
use view::design::{Face, rem};
use view::prelude::*;
use view::{Div, Rems};

use super::super::Look;

pub(super) const ICON: Rems = rem(16.);
const DOT: Rems = rem(8.);
const HAIR: Rems = rem(1.);
/// How far the line keeps from a mark.
const CLEAR: Rems = rem(4.);

/// The column the marks stand in: as wide as the face of who asked, which is the largest.
#[derive(Clone, Copy)]
pub(super) struct Lane {
    pub asker: Face,
    pub own: Face,
    beside: Rems,
}

const UNDER_A_FINGER: Lane = Lane {
    asker: Face::of(32.),
    own: Face::of(24.),
    beside: rem(12.),
};
const IN_A_WINDOW: Lane = Lane {
    asker: Face::of(24.),
    own: Face::of(20.),
    beside: rem(13.),
};

impl Lane {
    pub(super) fn of(look: &Look) -> Lane {
        match look.ladder.touch {
            true => UNDER_A_FINGER,
            false => IN_A_WINDOW,
        }
    }

    /// How far in from a row's own edge its words begin.
    pub(super) fn words(self) -> Rems {
        self.asker.side + self.beside
    }
}

/// Whether the line comes down to a mark, and whether it goes on from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Joined {
    pub above: bool,
    pub below: bool,
}

fn line(look: &Look) -> Div {
    let middle = Lane::of(look).asker.side * 0.5 - HAIR * 0.5;
    div()
        .absolute()
        .left(look.left + middle)
        .w(HAIR)
        .bg(look.theme.border_strong)
}

pub(super) fn dot(look: &Look) -> Div {
    div()
        .flex_none()
        .size(DOT)
        .rounded_full()
        .bg(look.theme.faint)
}

/// A row that hangs on the line by its mark.
pub(super) struct Hung<M> {
    pub mark: M,
    /// How tall the mark's box is, in whose middle it stands.
    pub tall: Rems,
    /// The room over the mark and under what it stands beside.
    pub room: Rems,
    pub joined: Joined,
}

impl<M: IntoElement> Hung<M> {
    pub(super) fn drawn<E>(self, row: E, held: impl IntoElement, look: &Look) -> E
    where
        E: Styled + ParentElement,
    {
        let lane = Lane::of(look);
        let above = self.joined.above;
        let above = above.then(|| line(look).top_0().h(self.room - CLEAR));
        let below = self.joined.below;
        let below = below.then(|| line(look).top(self.room + self.tall + CLEAR).bottom_0());
        let mark = div()
            .flex_none()
            .w(lane.asker.side)
            .h(self.tall)
            .flex()
            .items_center()
            .justify_center()
            .child(self.mark);
        look.inset(row)
            .relative()
            .w_full()
            .py(self.room)
            .flex()
            .items_start()
            .gap(lane.beside)
            .children(above)
            .children(below)
            .child(mark)
            .child(div().flex_1().min_w_0().child(held))
    }
}

/// What stands under a mark's words and past which the line only goes by.
pub(super) fn passed(held: impl IntoElement, joined: Joined, look: &Look) -> Div {
    let by = joined.below.then(|| line(look).top_0().bottom_0());
    let words = div().pl(Lane::of(look).words()).child(held);
    look.inset(div().relative().w_full())
        .children(by)
        .child(words)
}

pub(super) fn icon(name: &str, tone: Hsla) -> AnyElement {
    design::icon(name, ICON).text_color(tone).into_any_element()
}
