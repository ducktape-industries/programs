//! The places a node's motion crosses in, each one thing's for good (`codec.rs`, GROWING). What a
//! view built before a field was one a when wrote in `layout` to `voice` is read into the field it
//! is now, and nothing is written there. They go once no view on a network sends them.
use super::{
    Curve, Enter, Exit, Follows, Light, Motion, Moves, Pose, Press, Repeat, Ripple, Scroll, Timing,
};
use crate::ElementIdWire;
use crate::methods::LiveTrack;
use serde::{Deserialize, Serialize};
use std::ops::Not;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename = "Motion", remote = "Self")]
pub(super) struct Crossing {
    #[serde(skip_serializing_if = "Option::is_none")]
    enter: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    change: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    press: Option<Pressed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    repeat: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    light: Option<Lit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    goes: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ripple: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scrolled: Option<Scrolled>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dust: Option<Timing>,
    #[serde(skip_serializing_if = "Not::not")]
    later: bool,
    #[serde(skip_serializing_if = "Not::not")]
    line: bool,
    #[serde(skip_serializing_if = "Not::not")]
    over: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<Voiced>,
    #[serde(skip_serializing_if = "Option::is_none")]
    moves: Option<Moves>,
    #[serde(skip_serializing_if = "Option::is_none")]
    follows: Option<Follows>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
struct Leg {
    #[serde(skip_serializing_if = "crate::is_default")]
    pose: Pose,
    #[serde(skip_serializing_if = "crate::is_default")]
    timing: Timing,
    #[serde(skip_serializing_if = "Not::not")]
    alternate: bool,
    #[serde(skip_serializing_if = "Not::not")]
    joining: bool,
    #[serde(skip_serializing_if = "Not::not")]
    dust: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    light: Option<Light>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename = "Press", remote = "Self")]
struct Pressed {
    #[serde(skip_serializing_if = "crate::is_default")]
    duration_ms: u32,
    #[serde(skip_serializing_if = "crate::is_default")]
    delay_ms: u32,
    #[serde(skip_serializing_if = "crate::is_default")]
    curve: Curve,
    #[serde(skip_serializing_if = "Option::is_none")]
    ripple: Option<Ripple>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Lit {
    rest: f32,
    reach: f32,
    timing: Timing,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Scrolled {
    of: Option<ElementIdWire>,
    over: Option<f32>,
    pose: Pose,
    leaves: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Voiced {
    track: Option<LiveTrack>,
    pose: Pose,
}

crate::codec::sparse!(Crossing);
crate::codec::sparse!(Leg);
crate::codec::sparse!(Pressed);

impl From<Motion> for Crossing {
    fn from(motion: Motion) -> Self {
        Self {
            enter: motion.enter.map(|enter| Leg {
                pose: enter.pose,
                timing: enter.timing,
                joining: enter.joining,
                ..Leg::default()
            }),
            exit: motion.exit.map(|exit| Leg {
                pose: exit.pose,
                timing: exit.timing,
                dust: exit.dust,
                ..Leg::default()
            }),
            change: motion.change,
            press: motion.press.map(|press| Pressed {
                duration_ms: press.timing.duration_ms,
                delay_ms: press.timing.delay_ms,
                curve: press.timing.curve,
                ripple: press.ripple,
            }),
            repeat: motion.repeat.map(|repeat| Leg {
                pose: repeat.pose,
                timing: repeat.timing,
                alternate: repeat.alternate,
                light: repeat.light,
                ..Leg::default()
            }),
            height: motion.height,
            moves: motion.moves,
            follows: motion.follows,
            ..Self::default()
        }
    }
}

impl From<Crossing> for Motion {
    fn from(mut crossing: Crossing) -> Self {
        Self {
            enter: crossing.enters(),
            exit: crossing.leaves(),
            change: crossing.change.take(),
            press: crossing.presses(),
            repeat: crossing.repeats(),
            height: crossing.height.take(),
            moves: crossing.moves(),
            follows: crossing.follows(),
        }
    }
}

impl Crossing {
    fn enters(&mut self) -> Option<Enter> {
        let later = self.later;
        self.enter.take().map(|leg| Enter {
            pose: leg.pose,
            timing: leg.timing,
            joining: leg.joining || later,
        })
    }

    fn leaves(&mut self) -> Option<Exit> {
        let falls = self.dust.take().map(|timing| Leg {
            timing,
            dust: true,
            ..Leg::default()
        });
        falls.or(self.exit.take()).map(|leg| Exit {
            pose: leg.pose,
            timing: leg.timing,
            dust: leg.dust,
        })
    }

    fn presses(&mut self) -> Option<Press> {
        let spreads = self.ripple.take().map(|leg| Pressed {
            ripple: Some(Ripple {
                style: leg.pose.style,
                timing: leg.timing,
            }),
            ..Pressed::default()
        });
        let pressed = match (self.press.take(), spreads) {
            (Some(pressed), Some(spreads)) => Some(Pressed {
                ripple: spreads.ripple,
                ..pressed
            }),
            (pressed, spreads) => pressed.or(spreads),
        };
        pressed.map(|pressed| Press {
            timing: Timing {
                duration_ms: pressed.duration_ms,
                delay_ms: pressed.delay_ms,
                curve: pressed.curve,
            },
            ripple: pressed.ripple,
        })
    }

    fn repeats(&mut self) -> Option<Repeat> {
        let lit = self.light.take().map(|lit| Leg {
            timing: lit.timing,
            light: Some(Light {
                rest: lit.rest,
                reach: lit.reach,
            }),
            ..Leg::default()
        });
        lit.or(self.repeat.take()).map(|leg| Repeat {
            pose: leg.pose,
            timing: leg.timing,
            alternate: leg.alternate,
            light: leg.light,
        })
    }

    fn moves(&mut self) -> Option<Moves> {
        let slides = self.layout.is_some();
        let timing = self.goes.take().or(self.layout.take());
        let named = self.shared.take();
        let moved = timing.is_some() || named.is_some();
        let before = moved.then(|| Moves {
            timing: timing.unwrap_or_default(),
            slides: slides && named.is_some(),
            name: named,
            line: self.line,
            above: self.over,
        });
        self.moves.take().or(before)
    }

    fn follows(&mut self) -> Option<Follows> {
        let voiced = self.voice.take().map(|voiced| Follows {
            pose: voiced.pose,
            voice: voiced.track,
            ..Follows::default()
        });
        let scrolled = self.scrolled.take().map(|scrolled| Follows {
            pose: scrolled.pose,
            scroll: Some(Scroll {
                of: scrolled.of,
                distance: scrolled.over,
                from_pose: scrolled.leaves,
            }),
            ..Follows::default()
        });
        self.follows.take().or(voiced).or(scrolled)
    }
}
