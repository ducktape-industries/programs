//! A button that wakes. One that sends stands in ink, dim until a press would send. One that does something else
//! first sleeps smaller and grey, and its ground springs out into ink while its mark hops and turns over as the two
//! tones pass, so it is told from the ground all the way. Both stay in the tree: a first draw plays nothing.
use super::motion::along;
use super::{CHANGE, WAKES, eases, stands};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Hsla, Stateful, Theme};
use gpui::relative;

const HOP: Pixels = px(3.);
const SMALLER: f32 = 0.13;
const DIM: f32 = 0.7;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    Asleep,
    Dim,
    Awake,
}

impl Woken {
    pub fn sends(it_would: bool) -> Self {
        match it_would {
            true => Self::Awake,
            false => Self::Dim,
        }
    }
}

pub fn wakes(
    woken: Woken,
    tone: Hsla,
    held: impl IntoElement,
    theme: &Theme,
) -> [Stateful<Div>; 2] {
    let awake = woken == Woken::Awake;
    let ground = ground(woken, theme);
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

fn ground(woken: Woken, theme: &Theme) -> Stateful<Div> {
    let ink = theme.primary;
    let (smaller, tone, timing) = match woken {
        Woken::Asleep => (SMALLER, theme.surface_raised, CHANGE),
        Woken::Dim => (0., theme.background.blend(ink.opacity(DIM)), CHANGE),
        Woken::Awake => (0., ink, WAKES),
    };
    div()
        .id("woken-ground")
        .absolute()
        .inset(relative(smaller))
        .bg(tone)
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
