//! A star that fills from below as it is given: it swells past its size, comes back, and lets eight
//! dots go. Every part stays in the tree and rests alike before and after, so only the change plays
//! and taking the star back is at once.
use super::motion::along;
use super::{eases, icon, stands};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Hsla, Rems, Stateful, svg};
use gpui::{relative, rgb};
use std::f32::consts::TAU;

const SWOLLEN: f32 = 1.42;

const FILLS: Timing = along(240, 0, [0.3, 0.0, 0.2, 1.0]);
const SWELLS: Timing = along(150, 140, [0.0, 0.0, 0.3, 1.0]);
const COMES_BACK: Timing = along(170, 290, [0.4, 0.0, 0.2, 1.0]);
const FLIES: Timing = along(480, 180, [0.1, 0.8, 0.2, 1.0]);
const SHOWS: Timing = along(40, 180, [0.0, 0.0, 1.0, 1.0]);

const DOTS: usize = 8;
const FIRST_TURN: f32 = 0.2;
const DOT: f32 = 0.33;
const SETS_OFF: f32 = 0.8;
const LANDS: f32 = 1.9;

const FILLED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black" stroke="black" stroke-width="2" stroke-linejoin="round"><path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"/></svg>"#;

fn gold() -> Hsla {
    rgb(0xF5B301).into()
}

fn rim() -> Hsla {
    rgb(0xDB9C00).into()
}

fn spark(at: usize) -> Hsla {
    match at % 2 {
        0 => rgb(0xE8781E).into(),
        _ => gold(),
    }
}

fn plays(given: bool, timing: Timing) -> crate::motion::Motion {
    match given {
        true => eases(timing),
        false => stands(),
    }
}

fn sized(id: &'static str, inset: f32, motion: crate::motion::Motion) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset(relative(inset))
        .motion(motion)
}

fn dot(at: usize, given: bool) -> Stateful<Div> {
    let turn = TAU * at as f32 / DOTS as f32 + FIRST_TURN;
    let (away, side) = match given {
        true => (LANDS, 0.),
        false => (SETS_OFF, DOT),
    };
    let along = |towards: f32| relative(0.5 + away * towards - side / 2.);
    div()
        .id(("dot", at))
        .absolute()
        .left(along(turn.cos()))
        .top(along(turn.sin()))
        .size(relative(side))
        .rounded_full()
        .bg(spark(at))
        .motion(plays(given, FLIES))
}

pub fn star(given: bool, side: Rems, resting: Hsla) -> Stateful<Div> {
    let (grown, shrunk, lowered, shown, line) = match given {
        true => ((1. - SWOLLEN) / 2., (1. - 1. / SWOLLEN) / 2., 0., 1., rim()),
        false => (0., 0., 1., 0., resting),
    };
    let filled = div()
        .id("filled")
        .absolute()
        .left_0()
        .top(relative(lowered))
        .size_full()
        .overflow_hidden()
        .motion(plays(given, FILLS))
        .child(
            div()
                .id("held")
                .absolute()
                .left_0()
                .top(relative(-lowered))
                .size_full()
                .text_color(gold())
                .motion(plays(given, FILLS))
                .child(svg().data(FILLED).size_full()),
        );
    let edge = div()
        .id("edge")
        .absolute()
        .inset_0()
        .text_color(line)
        .motion(plays(given, FILLS))
        .child(icon("star", side).size_full());
    let dots = div()
        .id("dots")
        .absolute()
        .inset_0()
        .opacity(shown)
        .motion(plays(given, SHOWS))
        .children((0..DOTS).map(|at| dot(at, given)));
    let body = sized("grown", grown, plays(given, SWELLS)).child(
        sized("back", shrunk, plays(given, COMES_BACK))
            .child(filled)
            .child(edge),
    );
    div()
        .id("star")
        .relative()
        .size(side)
        .flex_none()
        .child(body)
        .child(dots)
}
