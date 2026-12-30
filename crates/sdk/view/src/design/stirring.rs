//! What an agent's face shows of its work: asleep, called to it, at work, asking, glad, stuck. It is told
//! by the pictures an agent wears for that (`Looks`), its own or those lent with its face, and by the face
//! without one until the app has decoded it. Only a face at work repeats anything.
use std::sync::Arc;

use super::bump::along;
use super::faces::{acts, ground, portrait};
use super::motion::{LAST_TO_WAIT, comes_from};
use super::{Face, ROOT, bumps, clears_from, face, of_px};
use crate::faces::{Wearer, Worn};
use crate::motion::{Motion, Pose, Repeat};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Image, Img, Stateful};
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
    /// Its work is done, and its face stays glad of it.
    Glad,
    /// Its work failed and does not go on.
    Stuck,
}

impl Stirs {
    pub fn nods_off(self) -> Option<u32> {
        match self {
            Self::Asleep { nods_off } => nods_off,
            Self::Finished => Some(GLAD_MS),
            Self::AtWork { .. } | Self::Asking | Self::Glad | Self::Stuck => None,
        }
    }

    fn look(self) -> Look {
        match self {
            Self::Asleep { .. } | Self::Finished => Look::Asleep,
            Self::AtWork { .. } => Look::Working,
            Self::Asking => Look::Asking,
            Self::Glad => Look::Glad,
            Self::Stuck => Look::Stuck,
        }
    }
}

const GLAD_MS: u32 = 2400;

const EYES_SHUT_MS: u32 = 700;
const GIVES_WAY_MS: u32 = 500;
const GIVES_WAY: Curve = along([0.45, 0., 0.55, 1.]);

/// A picture that lies on the face for the last of `steps` equal parts of each round.
struct Turn {
    steps: u32,
    round_ms: u32,
}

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

fn laid_over(look: Img) -> Div {
    div().absolute().top_0().left_0().size_full().child(look)
}

fn seen(opacity: f32) -> StyleRefinement {
    StyleRefinement::default().opacity(opacity)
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
    let is_called = worn.stirs == Some(Stirs::AtWork { called: true });
    let drawn = match in_its_look(&worn, size, theme) {
        Some(shown) => shown.children(moves_over_it(&worn, size, theme)),
        None => face(worn.wearer, size, theme),
    };
    match is_called {
        true => div().flex_none().child(bumps(0, drawn)),
        false => drawn,
    }
}

pub fn still(worn: Worn, size: impl Into<Face>, theme: &Theme) -> Div {
    let size = size.into();
    match in_its_look(&worn, size, theme) {
        Some(shown) => shown,
        None => face(worn.wearer, size, theme),
    }
}

fn in_its_look(worn: &Worn, size: Face, theme: &Theme) -> Option<Div> {
    let Worn {
        wearer,
        stirs,
        looks,
    } = worn;
    let at_it = stirs.filter(|_| acts(wearer.being))?;
    if looks.is_empty() {
        return None;
    }
    let shown = match looks.of(at_it.look()) {
        Some(look) => wearing(&look, wearer, size, theme),
        None => portrait(&wearer.picture.clone().drawn()?, wearer, size, theme),
    };
    let ground = ground(size, theme.surface_raised);
    Some(ground.relative().overflow_hidden().child(shown))
}

fn wearing(look: &Arc<Image>, wearer: &Wearer, size: Face, theme: &Theme) -> Img {
    let (without_it, its_theme) = (wearer.clone(), *theme);
    let stands = move || face(without_it.clone(), size, &its_theme).into_any_element();
    portrait(look, wearer, size, theme).with_loading(stands)
}

fn moves_over_it(worn: &Worn, size: Face, theme: &Theme) -> Option<Stateful<Div>> {
    let Worn {
        wearer,
        stirs,
        looks,
    } = worn;
    let own = |picture: &Arc<Image>| portrait(picture, wearer, size, theme);
    let avatar = wearer.picture.clone().drawn();
    let avatar = avatar.as_ref().map(own);
    match (*stirs)? {
        Stirs::Asleep { nods_off } => {
            let shuts_ms = nods_off? + EYES_SHUT_MS;
            Some(gives_way(laid_over(avatar?), "dozes", shuts_ms))
        }
        Stirs::AtWork { .. } => {
            let works_on = laid_over(own(&looks.of(Look::WorkingOn)?));
            Some(in_turn(works_on, "works-on", WORKS_ON))
        }
        Stirs::Finished => {
            let glad = looks.of(Look::Glad);
            let glad = glad.map(|glad| wearing(&glad, wearer, size, theme));
            Some(gives_way(laid_over(glad.or(avatar)?), "glad", GLAD_MS))
        }
        Stirs::Asking | Stirs::Glad | Stirs::Stuck => None,
    }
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
