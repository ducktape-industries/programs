//! A button that wakes when there is something for it to do: its ground springs out to its whole
//! size and into ink while what it holds hops on the way. Asleep and awake both stay in the tree,
//! so nothing plays when a screen first shows either.
use super::motion::along;
use super::{CHANGE, WAKES, eases, stands};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Stateful, Theme};
use gpui::Length;

const HOP: Pixels = px(3.);
const GOES: Timing = along(150, 60, [0.0, 0.0, 0.4, 1.0]);
const RETURNS: Timing = along(150, 210, [0.6, 0.0, 1.0, 1.0]);

pub fn woken_ground(awake: bool, smaller: impl Into<Length>, theme: &Theme) -> Stateful<Div> {
    let (inset, ink, timing) = match awake {
        true => (px(0.).into(), theme.primary, WAKES),
        false => (smaller.into(), theme.surface_raised, CHANGE),
    };
    div()
        .id("woken-ground")
        .absolute()
        .inset(inset)
        .bg(ink)
        .motion(eases(timing))
}

pub fn hops(awake: bool, held: impl IntoElement) -> Stateful<Div> {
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
