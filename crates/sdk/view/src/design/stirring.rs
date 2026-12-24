//! What an agent's face shows of its work: asleep while it has none, startled awake when it is
//! called, at work, asking, glad as it finishes, stuck. An agent wears its own pictures for that
//! (`Looks`) or, with no picture at all, the duck. Only a face at work repeats anything.
use std::sync::Arc;

use super::bump::{along, moved};
use super::faces::{acts, cornered, ground, paper, portrait, wears_the_duck};
use super::looks::{ASKING, ASLEEP, AWAKE, GLAD, NIGHT, SHUT, STARTLED, STUCK};
use super::motion::{LAST_TO_WAIT, comes_from};
use super::{Face, ROOT, bumps, clears_from, face, of_px};
use crate::faces::{Looks, Wearer, Worn};
use crate::motion::{Motion, Pose, Repeat};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Image, Img, Stateful};
use ::design::duck::NOD;
use gpui::{StyleRefinement, relative};
use identity_contract::Look;

/// What an agent's face shows of its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stirs {
    /// It has none. `nods_off` is how long after its face is first drawn it begins to fall
    /// asleep before the reader's eyes; `None` where it slept already.
    Asleep { nods_off: Option<u32> },
    /// It is at work, `called` to it before the reader's eyes.
    AtWork { called: bool },
    /// It waits for a person's answer.
    Asking,
    /// Its work ended before the reader's eyes: it is glad for a moment and falls asleep.
    Finished,
    /// Its work failed and does not go on.
    Stuck,
}

impl Stirs {
    pub fn nods_off(self) -> Option<u32> {
        match self {
            Self::Asleep { nods_off } => nods_off,
            Self::Finished => Some(GLAD_MS),
            Self::AtWork { .. } | Self::Asking | Self::Stuck => None,
        }
    }
}

const GLAD_MS: u32 = 2400;

const EYES_SHUT_MS: u32 = 700;
const NODS: Timing = Timing {
    duration_ms: 700,
    delay_ms: 900,
    curve: along([0.45, 0., 0.35, 1.]),
};

const GIVES_WAY_MS: u32 = 500;
const GIVES_WAY: Curve = along([0.45, 0., 0.55, 1.]);

const STARTLED_MS: u32 = 650;
const HOPS: f32 = 9. / 180.;
const LANDS: Timing = Timing {
    duration_ms: 300,
    delay_ms: 0,
    curve: along([0.45, 0., 0.35, 1.]),
};

/// A picture that lies on the face for the last of `steps` equal parts of each round.
struct Turn {
    steps: u32,
    round_ms: u32,
}

const BLINKS: Turn = Turn {
    steps: 21,
    round_ms: 2300,
};
const WORKS_ON: Turn = Turn {
    steps: 2,
    round_ms: 1400,
};

const Z: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 12 12\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M3 3H9L3 9H9\"/></svg>";
const ZS: u32 = 3;
const Z_SIDE: f32 = 11.;
const Z_SMALLEST: f32 = 8. / 11.;
const Z_FROM: [f32; 2] = [-5., 13.];
const Z_BESIDE: f32 = 2.;
const Z_FIRST_MS: u32 = 1700;
const Z_APART_MS: u32 = 420;
const Z_LASTS_MS: u32 = 1200;
const Z_SHOWS: Curve = along([0.2, 0.6, 0.4, 1.]);
const Z_GOES: Curve = along([0.6, 0., 0.8, 0.4]);

const APART_MS: u32 = 160;

pub fn nods_off_in_turn(at: usize) -> Option<u32> {
    let turns = u32::try_from(at).ok().filter(|_| at < LAST_TO_WAIT)?;
    Some(turns * APART_MS)
}

pub(super) fn awake(size: Face) -> Img {
    pictured(&AWAKE, size)
}

fn pictured(look: &Arc<Image>, size: Face) -> Img {
    cornered(img(Arc::clone(look)), size).size_full()
}

fn over(look: &Arc<Image>, size: Face) -> Div {
    laid_over(pictured(look, size))
}

fn laid_over(look: Img) -> Div {
    div().absolute().top_0().left_0().size_full().child(look)
}

fn seen(opacity: f32) -> StyleRefinement {
    StyleRefinement::default().opacity(opacity)
}

fn at_once(delay_ms: u32) -> Timing {
    Timing {
        duration_ms: 1,
        delay_ms,
        curve: Curve::default(),
    }
}

fn gives_way(layer: Div, name: &'static str, delay_ms: u32) -> Stateful<Div> {
    let goes = Timing {
        duration_ms: GIVES_WAY_MS,
        delay_ms,
        curve: GIVES_WAY,
    };
    (layer.id(name).opacity(0.)).motion(clears_from(seen(1.), goes))
}

fn in_turn(layer: Div, name: &'static str, turn: Turn) -> Stateful<Div> {
    let mut past = StyleRefinement::default();
    past.inset.top = Some(relative(1.).into());
    let round = Repeat {
        pose: Pose {
            style: Some(past),
            ..Default::default()
        },
        timing: Timing {
            duration_ms: turn.round_ms,
            delay_ms: 0,
            curve: Curve {
                bezier: None,
                spring_damping: None,
                steps: Some(turn.steps),
            },
        },
        ..Default::default()
    };
    layer
        .id(name)
        .top(relative(1. - turn.steps as f32))
        .motion(Motion {
            repeat: Some(round),
            ..Default::default()
        })
}

pub fn stirring(worn: Worn, size: impl Into<Face>, theme: &Theme) -> Div {
    let size = size.into();
    let Worn {
        wearer,
        stirs,
        looks,
    } = worn;
    let at_it = stirs.filter(|_| acts(wearer.being));
    let its_own = at_it.and_then(|stirs| in_its_own_looks(stirs, &looks, &wearer, size, theme));
    let the_duck = || {
        let stirs = at_it.filter(|_| wears_the_duck(&wearer))?;
        Some(as_the_duck(stirs, size))
    };
    let drawn = match its_own.or_else(the_duck) {
        Some(drawn) => drawn,
        None => face(wearer, size, theme),
    };
    match stirs {
        Some(Stirs::AtWork { called: true }) => div().flex_none().child(bumps(0, drawn)),
        _ => drawn,
    }
}

fn on_paper(size: Face) -> Div {
    ground(size, paper()).relative().overflow_hidden()
}

fn in_its_own_looks(
    stirs: Stirs,
    looks: &Looks,
    wearer: &Wearer,
    size: Face,
    theme: &Theme,
) -> Option<Div> {
    if looks.is_empty() {
        return None;
    }
    let avatar = wearer.picture.clone().drawn();
    let own = |picture: &Arc<Image>| portrait(picture, wearer, size, theme);
    let layer = |picture: &Arc<Image>| laid_over(own(picture));
    let shown = |look| {
        let picture = looks.of(look).or_else(|| avatar.clone())?;
        Some(on_paper(size).child(own(&picture)))
    };
    let face = match stirs {
        Stirs::Asleep { nods_off } => {
            let awake = nods_off.zip(avatar.as_ref());
            let dozes = awake.map(|(after_ms, avatar)| {
                gives_way(layer(avatar), "dozes", after_ms + EYES_SHUT_MS)
            });
            shown(Look::Asleep)?.children(dozes)
        }
        Stirs::AtWork { .. } => {
            let works_on = looks.of(Look::WorkingOn);
            let works_on = works_on.map(|look| in_turn(layer(&look), "works-on", WORKS_ON));
            shown(Look::Working)?.children(works_on)
        }
        Stirs::Asking => shown(Look::Asking)?,
        Stirs::Finished => {
            let glad = looks.of(Look::Glad).or(avatar.clone());
            let glad = glad.map(|glad| gives_way(layer(&glad), "glad", GLAD_MS));
            shown(Look::Asleep)?.children(glad)
        }
        Stirs::Stuck => shown(Look::Stuck)?,
    };
    Some(face)
}

fn as_the_duck(stirs: Stirs, size: Face) -> Div {
    match stirs {
        Stirs::Asleep { nods_off } => asleep(nods_off, size),
        Stirs::AtWork { called } => at_work(called, size),
        Stirs::Asking => on_paper(size).child(pictured(&ASKING, size)),
        Stirs::Finished => {
            let glad = gives_way(over(&GLAD, size), "glad", GLAD_MS);
            asleep(Some(GLAD_MS), size).child(glad)
        }
        Stirs::Stuck => on_paper(size).child(pictured(&STUCK, size)),
    }
}

fn asleep(nods_off: Option<u32>, size: Face) -> Div {
    let night = on_paper(size).child(pictured(&NIGHT, size));
    let Some(after_ms) = nods_off else {
        return night.child(over(&ASLEEP, size));
    };
    let side = size.side.0 * ROOT as f32;
    let (turns, by) = NOD.undone();
    let upright = Pose {
        rotate_turns: Some(turns),
        translate: Some(by.map(|share| share * side)),
        ..Default::default()
    };
    let nods = Timing {
        delay_ms: after_ms + NODS.delay_ms,
        ..NODS
    };
    let day = cornered(div(), size).absolute().inset_0().bg(paper());
    let day = gives_way(day, "day", after_ms + EYES_SHUT_MS);
    let head = over(&ASLEEP, size)
        .id("nods")
        .motion(comes_from(upright, nods));
    let awake = over(&AWAKE, size)
        .id("shuts-its-eyes")
        .opacity(0.)
        .motion(clears_from(seen(1.), at_once(after_ms + EYES_SHUT_MS)));
    night.child(day).child(head).child(awake)
}

fn at_work(called: bool, size: Face) -> Div {
    let ground = on_paper(size);
    let ground = match called {
        false => ground.child(pictured(&AWAKE, size)),
        true => {
            let calms = clears_from(seen(0.), at_once(STARTLED_MS));
            ground
                .child(over(&AWAKE, size).id("calms").motion(calms))
                .child(startled(size))
        }
    };
    ground.child(in_turn(over(&SHUT, size), "blinks", BLINKS))
}

fn startled(size: Face) -> Stateful<Div> {
    let hop = moved([0., -HOPS * size.side.0 * ROOT as f32]);
    let startled = over(&STARTLED, size)
        .id("startled")
        .opacity(0.)
        .motion(clears_from(seen(1.), at_once(STARTLED_MS)));
    div()
        .id("hops")
        .absolute()
        .inset_0()
        .motion(comes_from(hop, LANDS))
        .child(startled)
}

pub fn snores(after_ms: u32, size: impl Into<Face>, theme: &Theme) -> Div {
    let side = size.into().side.0 * ROOT as f32;
    let z = |nth: u32| {
        let delay_ms = after_ms + Z_FIRST_MS + nth * Z_APART_MS;
        let along = |curve| Timing {
            duration_ms: Z_LASTS_MS,
            delay_ms,
            curve,
        };
        let small = Pose {
            style: Some(seen(0.)),
            scale: Some(Z_SMALLEST),
            translate: Some(Z_FROM),
            ..Default::default()
        };
        let glyph = svg()
            .data(Z)
            .size(of_px(px(Z_SIDE)))
            .text_color(theme.muted);
        let shows = div()
            .id("shows")
            .motion(comes_from(small, along(Z_SHOWS)))
            .child(glyph);
        div()
            .id(("z", nth))
            .absolute()
            .left(px(side + Z_BESIDE + 2. * nth as f32))
            .top(px(side / 6. - Z_FROM[1] - Z_SIDE / 2.))
            .opacity(0.)
            .motion(clears_from(seen(1.), along(Z_GOES)))
            .child(shows)
    };
    div().absolute().top_0().left_0().children((0..ZS).map(z))
}

#[cfg(test)]
mod tests;
