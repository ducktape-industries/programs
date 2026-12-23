//! A share done, or a step that ends, drawn as a ring that sweeps to its new end and closes into a
//! check. The host turns a node and never bends one, so each half of the ring is an arc behind a box
//! over that half, turned in from where the share stood.
use super::{CHANGE, icon, of_px};
use crate::motion::{Leg, Motion, Pose};
use crate::prelude::*;
use crate::wire::{self, Curve, Timing};
use crate::{Canvas, Div, Stateful};
use gpui::StyleRefinement;
use std::f32::consts::{FRAC_PI_2, TAU};

const SWEEP_MS: f32 = 360.;
const WHOLE_TURN: f32 = 0.9999;
const RING_WIDTH: f32 = 3.;
const CHECK_SHARE: f32 = 0.6;

const EVEN: [f32; 4] = [0.2, 0.0, 0.0, 1.0];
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
pub(super) struct Arc {
    pub(super) from: f32,
    pub(super) to: f32,
}

/// How a ring is drawn: its side and its line's width in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ring {
    pub(super) side: f32,
    pub(super) width: f32,
}

pub(super) fn arc(of: Arc, ring: Ring, tone: Hsla) -> Canvas {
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
    fn holds(self, share: f32) -> f32 {
        share.clamp(self.begins, self.begins + 0.5)
    }

    fn sweep(self, was: f32, now: f32) -> Timing {
        let moves = (self.holds(now) - self.holds(was)).abs();
        let whole = (now - was).abs();
        let part = moves / whole;
        let sets_off = (now > was) == (self.begins == 0.);
        let alone = part > 1. - f32::EPSILON;
        let (delay, bezier) = match (alone, sets_off) {
            (true, _) => (0., EVEN),
            (false, true) => (0., SETS_OFF),
            (false, false) => (1. - part, ARRIVES),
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

    fn drawn(self, share: f32, was: f32, ring: Ring, tone: Hsla) -> Stateful<Div> {
        let (was_here, now_here) = (self.holds(was), self.holds(share));
        let rests = Arc {
            from: self.begins,
            to: now_here,
        };
        let turned = was_here - now_here;
        let (still, moving) = match turned.partial_cmp(&0.) {
            Some(std::cmp::Ordering::Less) => (None, Some(rests)),
            Some(std::cmp::Ordering::Greater) => {
                let going = Arc {
                    from: now_here - turned,
                    to: now_here,
                };
                (Some(rests), Some(going))
            }
            _ => (Some(rests), None),
        };
        let shown = |of: &Arc| of.to > of.from;
        let half = px(ring.side / 2.);
        let face = div()
            .absolute()
            .top_0()
            .left(match self.begins == 0. {
                true => -half,
                false => px(0.),
            })
            .size(px(ring.side));
        let still = still.filter(shown);
        let face = face
            .children(still.map(|of| arc(of, ring, tone).absolute().inset_0()))
            .children(moving.map(|of| {
                div()
                    .id(("sweep", (share * 10_000.) as u64))
                    .absolute()
                    .inset_0()
                    .motion(turned_from(turned, self.sweep(was, share)))
                    .child(arc(of, ring, tone))
            }));
        div()
            .id(self.key)
            .absolute()
            .top_0()
            .left(match self.begins == 0. {
                true => half,
                false => px(0.),
            })
            .w(half)
            .h_full()
            .overflow_hidden()
            .child(face)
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

pub(super) fn swept(
    share: f32,
    was: Option<f32>,
    ring: Ring,
    tone: Hsla,
    ground: Hsla,
) -> Stateful<Div> {
    let was = was.unwrap_or(share);
    let whole = Arc { from: 0., to: 1. };
    div()
        .id("ring")
        .relative()
        .flex_none()
        .size(px(ring.side))
        .child(arc(whole, ring, ground).absolute().inset_0())
        .child(RIGHT.drawn(share, was, ring, tone))
        .child(LEFT.drawn(share, was, ring, tone))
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

pub(super) fn closed_ring(ring: Ring, just_now: bool, theme: &Theme) -> Div {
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

pub fn done_ring(
    id: impl Into<ElementId>,
    done: usize,
    of: usize,
    was: Option<f32>,
    side: f32,
    theme: &Theme,
) -> Stateful<Div> {
    let ring = Ring {
        side,
        width: RING_WIDTH,
    };
    let share = done as f32 / of.max(1) as f32;
    let is_whole = done == of;
    let closes_now = was.is_some_and(|was| was < 1.);
    let (tone, ground) = (theme.foreground, theme.surface_raised);
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(format!("{done} of {of} done"))
        .relative()
        .flex_none()
        .size(px(side))
        .child(swept(share, was, ring, tone, ground))
        .when(is_whole, |shown| {
            shown.child(closed_ring(ring, closes_now, theme))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_past_the_half_hands_over_from_one_half_to_the_other() {
        let right = RIGHT.sweep(0.25, 0.75);
        let left = LEFT.sweep(0.25, 0.75);
        assert_eq!((right.delay_ms, right.duration_ms), (0, 180));
        assert_eq!((left.delay_ms, left.duration_ms), (180, 180));
        let back = [LEFT.sweep(0.75, 0.25), RIGHT.sweep(0.75, 0.25)];
        assert_eq!(back.map(|timing| timing.delay_ms), [0, 180]);
    }

    #[test]
    fn a_sweep_within_one_half_takes_the_whole_time() {
        let alone = RIGHT.sweep(0.25, 0.5);
        assert_eq!((alone.delay_ms, alone.duration_ms), (0, 360));
        assert_eq!(alone.curve.bezier, Some(EVEN));
    }
}
