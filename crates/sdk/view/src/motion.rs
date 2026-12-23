//! A view's half of the wire's motion (`wire::Motion`): the same triggers, with a pose's look
//! written as a style, lowered into the frame's style table like every other style.
use crate::{Lowering, wire};
use gpui::StyleRefinement;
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
        }
    }
}

impl Leg {
    fn into_wire(self, lowering: &Lowering<'_>) -> wire::Leg {
        wire::Leg {
            pose: wire::Pose {
                style: self.pose.style.map(|style| lowering.style(&style)),
                scale: self.pose.scale,
                rotate_turns: self.pose.rotate_turns,
                translate: self.pose.translate,
            },
            timing: self.timing,
            alternate: self.alternate,
        }
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
