//! A share drawn as a ring that sweeps to its new end, and the shares of a whole around one. The host
//! turns a node and never bends one, so each half of a ring is an arc behind a box over that half,
//! turned in from where the share stood.
use super::curve::stretch;
use super::{CHANGE, comes_from, fades_from, icon, of_px, pops_in};
use crate::motion::{Motion, Pose};
use crate::prelude::*;
use crate::wire::{self, Curve, Timing};
use crate::{Canvas, Div, Stateful};
use std::f32::consts::{FRAC_PI_2, TAU};

const SWEEP_MS: f32 = 360.;
const WHOLE_TURN: f32 = 0.9999;
const RING_WIDTH: f32 = 3.;
const MARK_SHARE: f32 = 0.6;

const EVEN: [f32; 4] = [0.2, 0.0, 0.0, 1.0];
const SETS_OFF: [f32; 4] = [0.4, 0.0, 1.0, 1.0];
const ARRIVES: [f32; 4] = [0.0, 0.0, 0.2, 1.0];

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
    line(of, ring, tone, Vec::new())
}

pub(super) fn dashed(ring: Ring, tone: Hsla, dash: Vec<f32>) -> Canvas {
    line(Arc { from: 0., to: 1. }, ring, tone, dash)
}

fn line(of: Arc, ring: Ring, tone: Hsla, dash: Vec<f32>) -> Canvas {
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
                dash,
                dash_offset: 0,
            }),
        }])
}

const GAP: f32 = 0.004;
const GOES_ROUND: [f32; 4] = [0.3, 0.0, 0.1, 1.0];

pub const ROUND: Timing = Timing {
    duration_ms: 900,
    delay_ms: 0,
    curve: Curve {
        bezier: Some(GOES_ROUND),
        spring_damping: None,
        steps: None,
    },
};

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

impl Half {
    fn shows(
        self,
        place: usize,
        share: Arc,
        ring: Ring,
        tone: Hsla,
        timing: Option<&Timing>,
    ) -> Option<Stateful<Div>> {
        let gap = GAP.min((share.to - share.from) / 4.);
        let shown = Arc {
            from: self.holds(share.from + gap),
            to: self.holds(share.to - gap),
        };
        if shown.to <= shown.from {
            return None;
        }
        let drawn = div().id(("share", place)).absolute().inset_0();
        let whole = arc(shown, ring, tone);
        let Some(timing) = timing else {
            return Some(drawn.child(whole));
        };
        let goes = stretch(timing, GOES_ROUND, shown.from, shown.to);
        let comes = Timing {
            duration_ms: 1,
            delay_ms: goes.delay_ms,
            ..CHANGE
        };
        let turns = div()
            .id("turns")
            .absolute()
            .inset_0()
            .motion(turned_from(shown.from - shown.to, goes))
            .child(whole);
        Some(drawn.motion(fades_from(0., comes)).child(turns))
    }
}

pub fn shares(
    shares: &[(f32, Hsla)],
    side: f32,
    width: f32,
    timing: Option<Timing>,
) -> Stateful<Div> {
    let ring = Ring { side, width };
    let whole = shares.iter().map(|(share, _)| share).sum::<f32>();
    let whole = whole.max(f32::EPSILON);
    let mut ends = 0.;
    let placed: Vec<(usize, Arc, Hsla)> = shares
        .iter()
        .enumerate()
        .map(|(place, (share, tone))| {
            let from = ends;
            ends += share / whole;
            (place, Arc { from, to: ends }, *tone)
        })
        .collect();
    let half = px(side / 2.);
    let halves = [RIGHT, LEFT].map(|of| {
        let (over, back) = match of.begins == 0. {
            true => (half, -half),
            false => (px(0.), px(0.)),
        };
        let shown = placed.iter().rev().filter_map(|(place, share, tone)| {
            of.shows(*place, *share, ring, *tone, timing.as_ref())
        });
        let face = div()
            .absolute()
            .top_0()
            .left(back)
            .size(px(side))
            .children(shown);
        div()
            .id(of.key)
            .absolute()
            .top_0()
            .left(over)
            .w(half)
            .h_full()
            .overflow_hidden()
            .child(face)
    });
    div()
        .id("shares")
        .relative()
        .flex_none()
        .size(px(side))
        .children(halves)
}

fn turned_from(turns: f32, timing: Timing) -> Motion {
    let pose = Pose {
        rotate_turns: Some(turns),
        ..Default::default()
    };
    comes_from(pose, timing)
}

pub fn swept(share: f32, was: Option<f32>, ring: Ring, tone: Hsla, ground: Hsla) -> Stateful<Div> {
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

/// What a closed ring says of its end.
#[derive(Clone, Copy)]
pub struct Closed {
    mark: &'static str,
    tone: Hsla,
}

impl Closed {
    pub fn done(theme: &Theme) -> Self {
        Self {
            mark: "check",
            tone: theme.success,
        }
    }

    pub fn turned_down(theme: &Theme) -> Self {
        Self {
            mark: "minus",
            tone: theme.danger,
        }
    }
}

pub fn closed_ring(ring: Ring, just_now: bool, closed: &Closed) -> Div {
    let tone = closed.tone;
    let fades = Timing {
        delay_ms: SWEEP_MS as u32,
        ..CHANGE
    };
    let whole = arc(Arc { from: 0., to: 1. }, ring, tone);
    let mark = icon(closed.mark, of_px(px(ring.side * MARK_SHARE))).text_color(tone);
    let over = |id: &'static str, comes: Motion| {
        let over = div().id(id).absolute().inset_0();
        over.when(just_now, |over| over.motion(comes))
    };
    div()
        .absolute()
        .inset_0()
        .child(over("closed", fades_from(0., fades)).child(whole))
        .child(
            over("done", pops_in(SWEEP_MS as u32))
                .flex()
                .items_center()
                .justify_center()
                .child(mark),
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
        .aria_label(says!(
            format!("{done} of {of} done"),
            format!("{of}개 중 {done}개 완료")
        ))
        .relative()
        .flex_none()
        .size(px(side))
        .child(swept(share, was, ring, tone, ground))
        .when(is_whole, |shown| {
            shown.child(closed_ring(ring, closes_now, &Closed::done(theme)))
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
