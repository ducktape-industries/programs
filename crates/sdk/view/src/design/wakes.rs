//! A button that wakes when there is something for it to do: its ground springs out whole and into ink while
//! what it holds hops, its tone turning over in one step as the ground passes between the two tones, so it is
//! told from the ground all the way. Both stay in the tree, so nothing plays when a screen first shows either.
use super::motion::along;
use super::{CHANGE, WAKES, eases, stands};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Hsla, Stateful, Theme};
use gpui::{DefiniteLength, relative};

const HOP: Pixels = px(3.);
const GOES: Timing = along(150, 60, [0.0, 0.0, 0.4, 1.0]);
const RETURNS: Timing = along(150, 210, [0.6, 0.0, 1.0, 1.0]);
const TURNS_LIGHT: Timing = turns_over(31);
const TURNS_BACK: Timing = turns_over(48);

const fn turns_over(after_ms: u32) -> Timing {
    Timing {
        duration_ms: after_ms,
        delay_ms: 0,
        curve: Curve {
            bezier: None,
            spring_damping: None,
            steps: Some(1),
        },
    }
}

pub fn wakes(
    awake: bool,
    smaller: impl Into<DefiniteLength>,
    tone: Hsla,
    held: impl IntoElement,
    theme: &Theme,
) -> [Stateful<Div>; 2] {
    let ground = ground(awake, smaller.into(), theme);
    let turns = match awake {
        true => TURNS_LIGHT,
        false => TURNS_BACK,
    };
    let toned = div()
        .id("woken-tone")
        .text_color(tone)
        .motion(eases(turns))
        .child(hops(awake, held));
    [ground, toned]
}

fn ground(awake: bool, smaller: DefiniteLength, theme: &Theme) -> Stateful<Div> {
    let whole = match smaller {
        DefiniteLength::Fraction(_) => relative(0.),
        DefiniteLength::Absolute(_) => px(0.).into(),
    };
    let (inset, ink, timing) = match awake {
        true => (whole, theme.primary, WAKES),
        false => (smaller, theme.surface_raised, CHANGE),
    };
    div()
        .id("woken-ground")
        .absolute()
        .inset(inset)
        .bg(ink)
        .motion(eases(timing))
}

fn hops(awake: bool, held: impl IntoElement) -> Stateful<Div> {
    let (away, timings) = match awake {
        true => (HOP, [eases(GOES), eases(RETURNS)]),
        false => (px(0.), [stands(), stands()]),
    };
    let [goes, returns] = timings;
    let back = div()
        .id("hops-back")
        .relative()
        .left(-away)
        .motion(returns)
        .child(held);
    div()
        .id("hops")
        .relative()
        .left(away)
        .motion(goes)
        .child(back)
}
