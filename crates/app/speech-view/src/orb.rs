//! What a live call is at, as one shape over its words: it listens, the agent thinks, or the voice
//! speaks. The view hears no loudness, so each moves at a pace of its own, and only while it is so.
use view::design::{Arc, Ladder, Ring, arc, of_px};
use view::motion::{Curve, Motion, Pose, Repeat, Timing};
use view::prelude::*;
use view::{Div, Stateful, StyleRefinement};

use crate::call::{Call, Stage};

const TALL: f32 = 200.;
const BODY: f32 = 88.;
const REACH: f32 = 140.;
const RINGS: [(f32, f32); 3] = [(104., 0.34), (120., 0.25), (136., 0.16)];
const RING_W: f32 = 2.;
const MIC: f32 = 26.;
const HUDDLED: f32 = 15.;
const BLOB: f32 = 48.;
const HEART: f32 = 34.;
const BAR_W: f32 = 4.;
const BAR_REACH: f32 = 17.;
const BARS: [(f32, u32); 5] = [(9., 460), (14., 380), (17., 540), (13., 420), (10., 500)];
const REST: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Listens,
    Thinks,
    Speaks,
}

impl At {
    fn word(self) -> &'static str {
        match self {
            At::Listens => "Listening",
            At::Thinks => "Thinking",
            At::Speaks => "Speaking",
        }
    }
}

impl Call {
    pub fn at(&self) -> Option<At> {
        let heard = self.stage == Stage::Live && !self.reconnecting;
        if !heard {
            return None;
        }
        let owes_an_answer = !self.talk.open.is_empty() || self.working().is_some();
        Some(match (self.talk.voice_speaks(), owes_an_answer) {
            (true, _) => At::Speaks,
            (false, true) => At::Thinks,
            (false, false) => At::Listens,
        })
    }
}

fn eased(duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms: 0,
        curve: Curve {
            bezier: Some([0.42, 0.0, 0.58, 1.0]),
            spring_damping: None,
            steps: None,
        },
    }
}

fn to_and_fro(pose: Pose, duration_ms: u32) -> Motion {
    Motion {
        repeat: Some(Repeat {
            pose,
            timing: eased(duration_ms),
            alternate: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn swells(to: f32) -> Pose {
    Pose {
        scale: Some(to),
        ..Default::default()
    }
}

fn centred(side: f32) -> Div {
    let inset = px((REACH - side) / 2.);
    div().absolute().top(inset).left(inset).size(px(side))
}

fn disc(side: f32, tone: Hsla) -> Div {
    centred(side).rounded_full().bg(tone)
}

fn listens(theme: &Theme) -> Div {
    let rings = RINGS.iter().zip(1..).map(|((side, shown), ring)| {
        let whole = Ring {
            side: *side,
            width: RING_W,
        };
        let faint = Pose {
            style: Some(StyleRefinement::default().opacity(0.4)),
            ..swells(1.06)
        };
        centred(*side)
            .id(("ring", ring as u64))
            .motion(to_and_fro(faint, 700 + 160 * ring))
            .child(arc(
                Arc { from: 0., to: 1. },
                whole,
                theme.agent.opacity(*shown),
            ))
    });
    let mic = design::icon("mic", of_px(px(MIC))).text_color(theme.agent);
    let body = disc(BODY, theme.agent_soft)
        .flex()
        .items_center()
        .justify_center()
        .child(mic);
    div().children(rings).child(body)
}

fn thinks(theme: &Theme) -> Div {
    let blobs = (0..3).map(|blob| {
        let angle = std::f32::consts::TAU * blob as f32 / 3.;
        let inset = |along: f32| px((REACH - BLOB) / 2. + HUDDLED * along);
        div()
            .absolute()
            .left(inset(angle.cos()))
            .top(inset(angle.sin()))
            .size(px(BLOB))
            .rounded_full()
            .bg(theme.agent.opacity(0.32))
    });
    let round = Pose {
        rotate_turns: Some(1.),
        ..Default::default()
    };
    let circles = Motion {
        repeat: Some(Repeat {
            pose: round,
            timing: Timing {
                duration_ms: 1500,
                ..Default::default()
            },
            ..Default::default()
        }),
        ..Default::default()
    };
    let circling = div()
        .id("circling")
        .absolute()
        .inset_0()
        .motion(circles)
        .children(blobs);
    div().child(circling).child(disc(HEART, theme.agent))
}

fn half_a_bar(up: bool, tall: f32, duration_ms: u32, theme: &Theme) -> Stateful<Div> {
    let away = match up {
        true => tall - REST,
        false => REST - tall,
    };
    let sinks = Pose {
        translate: Some([0., away]),
        ..Default::default()
    };
    let bar = div()
        .id("sounds")
        .absolute()
        .left_0()
        .w(px(BAR_W))
        .h(px(2. * tall))
        .rounded_full()
        .bg(theme.primary_foreground)
        .motion(to_and_fro(sinks, duration_ms));
    let bar = match up {
        true => bar.bottom(px(-tall)),
        false => bar.top(px(-tall)),
    };
    let half = match up {
        true => "up",
        false => "down",
    };
    div()
        .id(half)
        .relative()
        .w(px(BAR_W))
        .h(px(BAR_REACH))
        .overflow_hidden()
        .child(bar)
}

fn speaks(theme: &Theme) -> Div {
    let bars = BARS.iter().zip(0u64..).map(|((tall, duration_ms), bar)| {
        div()
            .id(("bar", bar))
            .flex()
            .flex_col()
            .child(half_a_bar(true, *tall, *duration_ms, theme))
            .child(half_a_bar(false, *tall, *duration_ms, theme))
    });
    let bars = centred(BODY)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(BAR_W + 2.))
        .children(bars);
    let body = disc(BODY, theme.agent)
        .id("body")
        .motion(to_and_fro(swells(0.93), 640));
    div().child(body).child(bars)
}

pub(crate) fn orb(at: At, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let shape = match at {
        At::Listens => listens(theme),
        At::Thinks => thinks(theme),
        At::Speaks => speaks(theme),
    };
    let shape = shape
        .id(at.word())
        .relative()
        .flex_none()
        .size(px(REACH))
        .motion(design::appears());
    let word = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(at.word());
    div()
        .id("voice-orb")
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(at.word())
        .flex_none()
        .h(px(TALL))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .border_b_1()
        .border_color(theme.border)
        .child(shape)
        .child(word)
}
