//! The small scenes an empty screen shows over its words. Each moves once as the screen appears
//! and then rests, so an empty screen left open costs nothing.
mod art;
#[cfg(test)]
mod tests;

use view::Div;
use view::design::{comes_from, pops_in, sprung};
use view::motion::{Motion, Pose, Timing};
use view::prelude::*;

pub const WIDE: Pixels = px(190.);
pub const TALL: Pixels = px(118.);

fn stage() -> Div {
    div().relative().flex_none().w(WIDE).h(TALL)
}

fn settles_from(height: f32, timing: Timing) -> Motion {
    let pose = Pose {
        translate: Some([0., height]),
        ..Pose::default()
    };
    comes_from(pose, timing)
}

pub fn by_a_fire() -> Div {
    stage()
        .child(art::HEARTH.at(10., 48., 90., 53.))
        .child(art::FIRE.at(120., 42., 58., 74.))
        .child(about_to_speak())
}

fn about_to_speak() -> Div {
    let dots = (0..3).map(|nth| {
        let hops = settles_from(-5., sprung(900, 1300 + 140 * nth, 0.3));
        div()
            .size(px(4.5))
            .rounded_full()
            .bg(rgb(0xffffff))
            .motion(hops)
    });
    div()
        .absolute()
        .left(px(70.))
        .top(px(10.))
        .w(px(42.))
        .h(px(23.))
        .rounded_full()
        .border_1()
        .border_color(rgb(0xe6e6e6))
        .bg(rgb(0x141414))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.5))
        .children(dots)
        .motion(pops_in(900))
}

pub fn in_a_hammock() -> Div {
    let settles = settles_from(-6., sprung(2200, 0, 0.26));
    stage().child(art::REST.at(5., 7., 180., 107.).motion(settles))
}

pub fn in_a_box() -> Div {
    const FRONT_RIM: f32 = 53.;
    let duck = art::PEEK.at(74., 14., 54., 47.);
    let looks_out = settles_from(40., sprung(620, 350, 0.55));
    let over_the_edge = div()
        .absolute()
        .left_0()
        .top_0()
        .w(WIDE)
        .h(px(FRONT_RIM))
        .overflow_hidden()
        .child(duck.motion(looks_out));
    stage()
        .child(art::CARTON.at(6., 34., 176., 78.))
        .child(over_the_edge)
}
