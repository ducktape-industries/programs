//! A soft light passing down over what an agent is reading, a line at its left keeping it company. It
//! says that it reads, never which line it has reached, and is drawn only while it does.
use view::motion::{Curve, Motion, Pose, Repeat, Timing};
use view::prelude::*;
use view::wire::gpui::{linear_color_stop, linear_gradient};
use view::{Div, Stateful, StyleRefinement, relative};

const LIGHT: f32 = 64.;
const LIT: f32 = 0.16;
const BESIDE: f32 = 6.;
const LINE: f32 = 2.;
const LINE_TO_LIGHT: f32 = 5.;

const PASSES: Timing = Timing {
    duration_ms: 2600,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: None,
        steps: None,
    },
};

fn passes() -> Motion {
    let past_the_end = StyleRefinement::default().top(relative(1.));
    Motion {
        repeat: Some(Repeat {
            pose: Pose {
                style: Some(past_the_end),
                ..Default::default()
            },
            timing: PASSES,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(crate) fn reads_over(id: impl Into<ElementId>, tone: Hsla) -> Stateful<Div> {
    let half = |from: f32, to: f32| {
        let stops = (
            linear_color_stop(tone.opacity(from), 0.),
            linear_color_stop(tone.opacity(to), 1.),
        );
        div()
            .w_full()
            .h(relative(0.5))
            .bg(linear_gradient(180., stops.0, stops.1))
    };
    let glow = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(LINE_TO_LIGHT))
        .right_0()
        .child(half(0., LIT))
        .child(half(LIT, 0.));
    let line = div()
        .absolute()
        .left_0()
        .top(relative(0.3))
        .h(relative(0.4))
        .w(px(LINE))
        .rounded_full()
        .bg(tone);
    let light = div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(LIGHT))
        .child(glow)
        .child(line);
    let passing = div()
        .id("light")
        .absolute()
        .left_0()
        .top(relative(0.))
        .w_full()
        .h_full()
        .motion(passes())
        .child(light);
    let way = div()
        .absolute()
        .top(px(-LIGHT))
        .bottom_0()
        .left_0()
        .right_0()
        .child(passing);
    div()
        .id(id)
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(-BESIDE - LINE_TO_LIGHT))
        .right(px(-BESIDE))
        .overflow_hidden()
        .child(way)
}
