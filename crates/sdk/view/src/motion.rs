//! A view's half of the wire's motion (`wire::Motion`): the same whens, with a pose's look written
//! as a style, lowered into the frame's style table like every other style.
use crate::methods::LiveTrack;
use crate::{Lowering, wire};
use gpui::{ElementId, StyleRefinement};
pub use wire::{Curve, Light, Moves, Timing};

#[derive(Clone, Default)]
pub struct Motion {
    pub enter: Option<Enter>,
    pub exit: Option<Exit>,
    pub change: Option<Timing>,
    pub height: Option<Timing>,
    pub press: Option<Press>,
    pub repeat: Option<Repeat>,
    pub moves: Option<Moves>,
    pub follows: Option<Follows>,
}

#[derive(Clone, Default)]
pub struct Enter {
    pub pose: Pose,
    pub timing: Timing,
    pub joining: bool,
}

#[derive(Clone, Default)]
pub struct Exit {
    pub pose: Pose,
    pub timing: Timing,
    pub dust: bool,
}

#[derive(Clone, Default)]
pub struct Press {
    pub timing: Timing,
    pub ripple: Option<Ripple>,
}

#[derive(Clone, Default)]
pub struct Ripple {
    pub style: StyleRefinement,
    pub timing: Timing,
}

#[derive(Clone, Default)]
pub struct Repeat {
    pub pose: Pose,
    pub timing: Timing,
    pub alternate: bool,
    pub light: Option<Light>,
}

#[derive(Clone, Default)]
pub struct Follows {
    pub pose: Pose,
    pub scroll: Option<Scroll>,
    pub voice: Option<LiveTrack>,
    pub plays: Option<ElementId>,
}

#[derive(Clone, Default)]
pub struct Scroll {
    pub of: Option<ElementId>,
    pub distance: Option<f32>,
    pub from_pose: bool,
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
        wire::Motion {
            enter: self.enter.map(|enter| wire::Enter {
                pose: enter.pose.into_wire(lowering),
                timing: enter.timing,
                joining: enter.joining,
            }),
            exit: self.exit.map(|exit| wire::Exit {
                pose: exit.pose.into_wire(lowering),
                timing: exit.timing,
                dust: exit.dust,
            }),
            change: self.change,
            height: self.height,
            press: self.press.map(|press| wire::Press {
                timing: press.timing,
                ripple: press.ripple.map(|ripple| wire::Ripple {
                    style: Some(lowering.style(&ripple.style)),
                    timing: ripple.timing,
                }),
            }),
            repeat: self.repeat.map(|repeat| wire::Repeat {
                pose: repeat.pose.into_wire(lowering),
                timing: repeat.timing,
                alternate: repeat.alternate,
                light: repeat.light,
            }),
            moves: self.moves,
            follows: self.follows.map(|follows| wire::Follows {
                pose: follows.pose.into_wire(lowering),
                scroll: follows.scroll.map(Scroll::into_wire),
                voice: follows.voice,
                plays: follows.plays.map(crate::element::wire_id),
            }),
        }
    }
}

impl Scroll {
    fn into_wire(self) -> wire::Scroll {
        wire::Scroll {
            of: self.of.map(crate::element::wire_id),
            distance: self.distance,
            from_pose: self.from_pose,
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
