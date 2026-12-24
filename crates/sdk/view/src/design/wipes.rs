//! What passes over words from left to right, as a pen does: a cover that leaves them, or the words
//! themselves coming. A box as wide as the words travels across them and what it holds travels back
//! as far, so the words stand where they are and only the box's edge moves.
use crate::motion::{Enter, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful};
use gpui::{StyleRefinement, relative};

pub const STRIKE: Timing = Timing {
    duration_ms: 330,
    delay_ms: 200,
    curve: Curve {
        bezier: Some([0.4, 0.0, 0.2, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

fn travels(from: f32, timing: Timing) -> Motion {
    let mut stood = StyleRefinement::default();
    stood.inset.left = Some(relative(from).into());
    Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(stood),
                ..Default::default()
            },
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn travelling(id: impl Into<ElementId>, from: f32, to: f32, timing: Timing) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left(relative(to))
        .size_full()
        .motion(travels(from, timing))
}

pub fn wipes_off(
    id: impl Into<ElementId>,
    cover: impl IntoElement,
    timing: Timing,
) -> Stateful<Div> {
    let held = travelling("held", 0., -1., timing.clone()).child(cover);
    travelling(id, 0., 1., timing).overflow_hidden().child(held)
}

pub fn wipes_in(
    id: impl Into<ElementId>,
    words: impl IntoElement,
    timing: Timing,
) -> Stateful<Div> {
    let held = travelling("held", 1., 0., timing.clone()).child(words);
    travelling(id, -1., 0., timing)
        .overflow_hidden()
        .child(held)
}
