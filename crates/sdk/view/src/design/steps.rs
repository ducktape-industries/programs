//! One step of a job that takes several, as a ring beside its words: it waits empty, an arc goes
//! round it while the step is under way, and it closes into a check as the step ends. Nobody knows
//! how far a step has come, so the arc keeps its length until then.
use super::Ladder;
use super::rim::{ARC, goes_round_on};
use super::ring::{Arc, Ring, arc, closed_ring, swept};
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
    let stood = match (step, was) {
        (Step::Waits, _) => return drawn.child(whole(theme.border_strong)),
        (Step::Going, _) => return drawn.child(goes_round_on(ring, tone, ground)),
        (Step::Done, Some(Step::Going)) => Some(ARC.to),
        (Step::Done, Some(Step::Waits)) => Some(0.),
        (Step::Done, _) => None,
    };
    drawn
        .children(stood.map(|stood| swept(1., Some(stood), ring, tone, ground)))
        .child(closed_ring(ring, stood.is_some(), theme))
}
