//! The small scenes an empty screen shows over its words: a night by a fire, a hammock, an open box,
//! each with the duck in it. What stands in one moves once as the screen appears and then rests, so
//! an empty screen left open costs nothing.
mod art;
#[cfg(test)]
mod tests;

pub use art::{Art, duck};

use art::moves;
use view::Div;
use view::prelude::*;
use view::wire::{Curve, Timing};

pub const WIDE: Pixels = px(190.);
pub const TALL: Pixels = px(118.);

const WHITE: u32 = 0xffffff;

const FIRE: [f32; 2] = [108.6, 61.];
const FIRE_WIDE: f32 = 48.;

const fn eased(delay_ms: u32, duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: Some([0.2, 0., 0., 1.]),
            spring_damping: None,
            steps: None,
        },
    }
}

const fn sprung(delay_ms: u32, duration_ms: u32, damping: f32) -> Timing {
    Timing {
        duration_ms,
        delay_ms,
        curve: Curve {
            bezier: None,
            spring_damping: Some(damping),
            steps: None,
        },
    }
}

fn stage(ground: &'static Art) -> Div {
    div()
        .relative()
        .flex_none()
        .w(WIDE)
        .h(TALL)
        .child(ground.at(0., 0., 190., 118.))
}

fn disc(x: f32, y: f32, radius: f32, fill: Hsla) -> Div {
    div()
        .absolute()
        .left(px(x - radius))
        .top(px(y - radius))
        .size(px(radius * 2.))
        .rounded_full()
        .bg(fill)
}

/// A room where nobody spoke yet: the duck by a fire, about to say something.
pub fn by_a_fire() -> Div {
    const STARS: [(f32, f32, f32, f32); 14] = [
        (14., 14., 0.8, 0.69),
        (26., 40., 1.2, 0.5),
        (39., 11., 1.2, 0.82),
        (52., 27., 0.8, 0.56),
        (70., 8., 0.8, 0.63),
        (12., 62., 0.8, 0.44),
        (116., 30., 0.8, 0.56),
        (121., 51., 1.2, 0.44),
        (138., 10., 0.8, 0.75),
        (147., 31., 1.2, 0.69),
        (158., 54., 0.8, 0.5),
        (166., 16., 1.2, 0.88),
        (178., 38., 0.8, 0.63),
        (182., 61., 0.8, 0.44),
    ];
    let stars = STARS.iter().enumerate().map(|(nth, (x, y, wide, bright))| {
        let lights = moves::fades(eased(90 * nth as u32, 900));
        disc(*x, *y, *wide, rgb(WHITE).opacity(*bright).into()).motion(lights)
    });
    let glow = disc(132., 92., 26., rgb(0xf28c28).opacity(0.22).into());
    stage(&art::CAMP)
        .children(stars)
        .child(duck::SITS.at(34., 38., 66., 66.))
        .child(glow.motion(moves::grows(0.6, sprung(0, 2600, 0.2))))
        .child(flame().motion(moves::grows(0.7, sprung(0, 3000, 0.16))))
        .child(art::LOGS.at(FIRE[0], FIRE[1], FIRE_WIDE, FIRE_WIDE))
        .child(about_to_speak())
}

fn flame() -> Div {
    const FOOT_BELOW_THE_MIDDLE: f32 = 13.5;
    div()
        .absolute()
        .left(px(FIRE[0]))
        .top(px(FIRE[1] + FOOT_BELOW_THE_MIDDLE))
        .size(px(FIRE_WIDE))
        .child(art::FLAME.at(0., -FOOT_BELOW_THE_MIDDLE, FIRE_WIDE, FIRE_WIDE))
}

fn about_to_speak() -> Div {
    let dots = (0..3).map(|nth| {
        let hops = moves::comes_from([0., -5.], sprung(1300 + 140 * nth, 900, 0.3));
        disc(13. + 10. * nth as f32, 12., 2.4, rgb(0x8a8a86).into()).motion(hops)
    });
    div()
        .absolute()
        .left(px(84.))
        .top(px(14.))
        .w(px(46.))
        .h(px(24.))
        .rounded(px(12.))
        .bg(rgb(WHITE))
        .children(dots)
        .motion(moves::grows(0.02, sprung(900, 420, 0.5)))
}

/// A list with nothing left on it: the duck asleep in a hammock that swings to a stop.
pub fn in_a_hammock() -> Div {
    const SWING: Timing = sprung(0, 5200, 0.22);
    let breaths = [(124., 35., 9.), (131., 22., 11.), (139., 8., 13.)];
    let breaths = breaths.into_iter().zip(0..).map(|((x, y, side), nth)| {
        let rises = moves::rises([-6., 12.], eased(700 + 650 * nth, 900));
        art::ZED.at(x, y, side, side).motion(rises)
    });
    let duck = duck::ASLEEP.at(64., 29., 60., 60.);
    let hammock = art::HAMMOCK.at(20.5, 49., 150., 51.6);
    stage(&art::GARDEN)
        .child(duck.motion(moves::comes_from([7., 1.], SWING)))
        .child(hammock.motion(moves::comes_from([2., 0.], SWING)))
        .children(breaths)
}

/// A folder with nothing in it: the duck looks out of an open box.
pub fn in_a_box() -> Div {
    let duck = duck::LOOKS_OUT.at(22., 20., 66., 66.);
    let looks_out = moves::comes_from([0., 56.], sprung(350, 620, 0.55));
    let over_the_edge = div()
        .absolute()
        .left(px(40.))
        .top_0()
        .w(px(120.))
        .h(px(74.))
        .overflow_hidden()
        .child(duck.motion(looks_out));
    stage(&art::ROOM)
        .child(over_the_edge)
        .child(art::BOX.at(31., 50., 128., 62.))
}
