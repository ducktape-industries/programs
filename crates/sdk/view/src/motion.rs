//! A view's half of the wire's motion (`wire::Motion`): the same triggers, with a pose's look
//! written as a style, lowered into the frame's style table like every other style.
use crate::methods::LiveTrack;
use crate::{Lowering, wire};
use gpui::{ElementId, StyleRefinement};
pub use wire::{Curve, Light, Timing};

#[derive(Clone, Default)]
pub struct Motion {
    pub enter: Option<Leg>,
    pub exit: Option<Leg>,
    pub change: Option<Timing>,
    pub press: Option<Timing>,
    pub repeat: Option<Leg>,
    pub layout: Option<Timing>,
    pub shared: Option<String>,
    pub light: Option<Light>,
    pub goes: Option<Timing>,
    pub height: Option<Timing>,
    pub ripple: Option<Leg>,
    pub scrolled: Option<Scrolled>,
    pub dust: Option<Timing>,
    pub later: bool,
    pub line: bool,
    pub over: bool,
    pub voice: Option<Voiced>,
}

#[derive(Clone, Default)]
pub struct Scrolled {
    pub of: Option<ElementId>,
    pub over: Option<f32>,
    pub pose: Pose,
    pub leaves: bool,
}

#[derive(Clone)]
pub struct Voiced {
    pub track: LiveTrack,
    pub pose: Pose,
}

#[derive(Clone, Default)]
pub struct Leg {
    pub pose: Pose,
    pub timing: Timing,
    pub alternate: bool,
}

#[derive(Clone, Default)]
pub struct Pose {
    pub style: Option<StyleRefinement>,
    pub scale: Option<f32>,
    pub rotate_turns: Option<f32>,
    pub translate: Option<[f32; 2]>,
}

impl Motion {
    pub(crate) fn into_wire(self, lowering: &Lowering<'_>) -> wire::Motion {
        let leg = |leg: Option<Leg>| leg.map(|leg| leg.into_wire(lowering));
        wire::Motion {
            enter: leg(self.enter),
            exit: leg(self.exit),
            change: self.change,
            press: self.press,
            repeat: leg(self.repeat),
            layout: self.layout,
            shared: self.shared,
            light: self.light,
            goes: self.goes,
            height: self.height,
            ripple: leg(self.ripple),
            scrolled: self.scrolled.map(|scrolled| scrolled.into_wire(lowering)),
            dust: self.dust,
            later: self.later,
            line: self.line,
            over: self.over,
            voice: self.voice.map(|voice| wire::Voiced {
                track: Some(voice.track),
                pose: voice.pose.into_wire(lowering),
            }),
        }
    }
}

impl Leg {
    fn into_wire(self, lowering: &Lowering<'_>) -> wire::Leg {
        wire::Leg {
            pose: self.pose.into_wire(lowering),
            timing: self.timing,
            alternate: self.alternate,
        }
    }
}

impl Scrolled {
    fn into_wire(self, lowering: &Lowering<'_>) -> wire::Scrolled {
        wire::Scrolled {
            of: self.of.map(crate::element::wire_id),
            over: self.over,
            pose: self.pose.into_wire(lowering),
            leaves: self.leaves,
        }
    }
}

impl Pose {
    fn into_wire(self, lowering: &Lowering<'_>) -> wire::Pose {
        wire::Pose {
            style: self.style.map(|style| lowering.style(&style)),
            scale: self.scale,
            rotate_turns: self.rotate_turns,
            translate: self.translate,
        }
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
