//! A line that gives its place to the next: the one that stood rolls up out of it as the new one
//! comes from under it, and neither is seen past the place's edges.
use crate::motion::{Enter, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Rems, Stateful};
use gpui::StyleRefinement;

pub const ROLL: Timing = Timing {
    duration_ms: 320,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.2, 0.0, 0.0, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

fn rolling(stood: StyleRefinement) -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(stood),
                ..Default::default()
            },
            timing: ROLL,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn seen(opacity: f32) -> StyleRefinement {
    StyleRefinement {
        opacity: Some(opacity),
        ..Default::default()
    }
}

pub fn rolls(
    id: impl Into<ElementId>,
    line: Rems,
    was: Stateful<Div>,
    now: Stateful<Div>,
) -> Stateful<Div> {
    let mut stood = StyleRefinement::default();
    stood.inset.top = Some(Rems(0.).into());
    let place = |held: Stateful<Div>| {
        div()
            .h(line)
            .max_w_full()
            .flex_none()
            .flex()
            .items_center()
            .child(held)
    };
    let held = div()
        .id("rolled")
        .relative()
        .top(Rems(-line.0))
        .max_w_full()
        .flex()
        .flex_col()
        .items_start()
        .motion(rolling(stood))
        .child(place(was.opacity(0.).motion(rolling(seen(1.)))))
        .child(place(now.motion(rolling(seen(0.)))));
    div()
        .id(id)
        .h(line)
        .min_w(px(0.))
        .max_w_full()
        .overflow_hidden()
        .child(held)
}
