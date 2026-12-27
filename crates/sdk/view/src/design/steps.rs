//! One step of a job that takes several, as a ring beside its words: empty as it waits, an arc that
//! goes round it as it runs, of one length since nobody knows how far it has come, and a ring that
//! closes as it ends, into a check, or round a bar where the end is a no that somebody said.
use super::Ladder;
use super::rim::{ARC, goes_round_on};
use super::ring::{Arc, Closed, Ring, arc, closed_ring, swept};
use crate::prelude::*;
use crate::{Div, Stateful};

const LINE: f32 = 2.;
const UNDER_A_POINTER: f32 = 15.;
const UNDER_A_FINGER: f32 = 18.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Waits,
    Going,
    Done,
    TurnedDown,
}

pub fn step(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    step: Step,
    was: Option<Step>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let ring = Ring {
        side: match ladder.touch {
            true => UNDER_A_FINGER,
            false => UNDER_A_POINTER,
        },
        width: LINE,
    };
    let whole = |tone: Hsla| arc(Arc { from: 0., to: 1. }, ring, tone);
    let drawn = div()
        .id(id)
        .role(Role::Image)
        .aria_label(label)
        .relative()
        .flex_none()
        .size(px(ring.side));
    let (tone, ground) = (theme.foreground, theme.surface_raised);
    let closed = match step {
        Step::Waits => return drawn.child(whole(theme.border_strong)),
        Step::Going => return drawn.child(goes_round_on(ring, tone, ground)),
        Step::Done => Closed::done(theme),
        Step::TurnedDown => Closed::turned_down(theme),
    };
    let stood = match was {
        Some(Step::Going) => Some(ARC.to),
        Some(Step::Waits) => Some(0.),
        Some(Step::Done | Step::TurnedDown) | None => None,
    };
    drawn
        .children(stood.map(|stood| swept(1., Some(stood), ring, tone, ground)))
        .child(closed_ring(ring, stood.is_some(), &closed))
}
