//! A ring drawn for less than its first half that sweeps on to the whole and closes into a check. The
//! host turns a node and never bends one, so each half of the ring is an arc behind a box over that
//! half, turned in from where the ring stood.
use super::{CHANGE, icon, of_px};
use crate::motion::{Leg, Motion, Pose};
use crate::prelude::*;
use crate::wire::{self, Curve, Timing};
use crate::{Canvas, Div, Stateful};
use gpui::StyleRefinement;
use std::f32::consts::{FRAC_PI_2, TAU};

const SWEEP_MS: f32 = 360.;
const WHOLE_TURN: f32 = 0.9999;
const CHECK_SHARE: f32 = 0.6;

const SETS_OFF: [f32; 4] = [0.4, 0.0, 1.0, 1.0];
const ARRIVES: [f32; 4] = [0.0, 0.0, 0.2, 1.0];

const POPS: Timing = Timing {
    duration_ms: 420,
    delay_ms: SWEEP_MS as u32,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.55),
        steps: None,
    },
};

/// The part of a ring from one share of its turn to another, clockwise from the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub from: f32,
    pub to: f32,
}

/// How a ring is drawn: its side and its line's width in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub side: f32,
    pub width: f32,
}

pub fn arc(of: Arc, ring: Ring, tone: Hsla) -> Canvas {
    let middle = ring.side / 2.;
    let radius = middle - ring.width / 2.;
    let angle = |share: f32| share * TAU - FRAC_PI_2;
    let begins = angle(of.from);
    let ends = angle(of.to.min(of.from + WHOLE_TURN));
    let first = [
        middle + radius * begins.cos(),
        middle + radius * begins.sin(),
    ];
    canvas()
        .size(px(ring.side))
        .draw([wire::CanvasCommand::Draw {
            shape: wire::CanvasShape::Path(vec![
                wire::CanvasSegment::Move(first),
                wire::CanvasSegment::Arc {
                    center: [middle, middle],
                    radius,
                    start: begins,
                    end: ends,
                },
            ]),
            fill: None,
            even_odd: false,
            stroke: Some(wire::CanvasStroke {
                color: tone,
                width: ring.width,
                cap: wire::CanvasLineCap::Butt,
                join: wire::CanvasLineJoin::Round,
                dash: Vec::new(),
                dash_offset: 0,
            }),
        }])
}

#[derive(Clone, Copy)]
struct Half {
    key: &'static str,
    begins: f32,
}

const RIGHT: Half = Half {
    key: "right",
    begins: 0.,
};
const LEFT: Half = Half {
    key: "left",
    begins: 0.5,
};

impl Half {
    fn is_first(self) -> bool {
        self.begins == 0.
    }

    fn missing(self, was: f32) -> f32 {
        self.begins + 0.5 - was.max(self.begins)
    }

    fn sweep(self, was: f32) -> Timing {
        let part = self.missing(was) / (1. - was);
        let (delay, bezier) = match self.is_first() {
            true => (0., SETS_OFF),
            false => (1. - part, ARRIVES),
        };
        Timing {
            duration_ms: (SWEEP_MS * part) as u32,
            delay_ms: (SWEEP_MS * delay) as u32,
            curve: Curve {
                bezier: Some(bezier),
                ..Default::default()
            },
        }
    }

    fn drawn(self, was: f32, ring: Ring, tone: Hsla) -> Stateful<Div> {
        let half = px(ring.side / 2.);
        let (over, back) = match self.is_first() {
            true => (half, -half),
            false => (px(0.), px(0.)),
        };
        let whole = Arc {
            from: self.begins,
            to: self.begins + 0.5,
        };
        let sweeps = div()
            .id("sweep")
            .absolute()
            .top_0()
            .left(back)
            .size(px(ring.side))
            .motion(turned_from(-self.missing(was), self.sweep(was)))
            .child(arc(whole, ring, tone));
        div()
            .id(self.key)
            .absolute()
            .top_0()
            .left(over)
            .w(half)
            .h_full()
            .overflow_hidden()
            .child(sweeps)
    }
}

fn turned_from(turns: f32, timing: Timing) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: Pose {
                rotate_turns: Some(turns),
                ..Default::default()
            },
            timing,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn swept(was: f32, ring: Ring, tone: Hsla, ground: Hsla) -> Stateful<Div> {
    let whole = Arc { from: 0., to: 1. };
    div()
        .id("ring")
        .relative()
        .flex_none()
        .size(px(ring.side))
        .child(arc(whole, ring, ground).absolute().inset_0())
        .child(RIGHT.drawn(was, ring, tone))
        .child(LEFT.drawn(was, ring, tone))
}

fn comes_after_the_sweep(pose: Pose, timing: Timing) -> Motion {
    Motion {
        enter: Some(Leg {
            pose,
            timing,
            alternate: false,
        }),
        ..Default::default()
    }
}

pub fn closed_ring(ring: Ring, just_now: bool, theme: &Theme) -> Div {
    let tone = theme.success;
    let hidden = Pose {
        style: Some(StyleRefinement {
            opacity: Some(0.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let small = Pose {
        scale: Some(0.),
        ..Default::default()
    };
    let fades = Timing {
        delay_ms: SWEEP_MS as u32,
        ..CHANGE
    };
    let whole = arc(Arc { from: 0., to: 1. }, ring, tone);
    let check = icon("check", of_px(px(ring.side * CHECK_SHARE))).text_color(tone);
    let over = |id: &'static str, motion: Motion| {
        let over = div().id(id).absolute().inset_0();
        match just_now {
            true => over.motion(motion),
            false => over,
        }
    };
    div()
        .absolute()
        .inset_0()
        .child(over("closed", comes_after_the_sweep(hidden, fades)).child(whole))
        .child(
            over("done", comes_after_the_sweep(small, POPS))
                .flex()
                .items_center()
                .justify_center()
                .child(check),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_half_hands_the_sweep_over_to_the_second_wherever_the_ring_stood() {
        let when = |half: Half, was: f32| {
            let sweep = half.sweep(was);
            (sweep.delay_ms, sweep.duration_ms)
        };
        assert_eq!(
            [RIGHT, LEFT].map(|half| when(half, 0.)),
            [(0, 180), (180, 180)]
        );
        assert_eq!(
            [RIGHT, LEFT].map(|half| when(half, 0.3)),
            [(0, 102), (102, 257)]
        );
    }
}
