//! How a node moves, by when it does: as it enters or leaves, as its look or its height changes, while
//! it is pressed, over and over, as it stands elsewhere, or with something it follows. A field is one
//! such when, and what plays then is said in it. The host plays it; the view never waits on it.
use crate::methods::LiveTrack;
use crate::{ElementIdWire, StyleId};
use serde::{Deserialize, Serialize};

mod crossing;
use crossing::Crossing;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Crossing", into = "Crossing")]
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

/// As the node comes into the tree: from `pose` to its own look. With `joining`, only where what holds
/// it was drawn before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Enter {
    pub pose: Pose,
    pub timing: Timing,
    pub joining: bool,
}

/// As the node goes out of the tree: from its own look to `pose`, or as `dust`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exit {
    pub pose: Pose,
    pub timing: Timing,
    pub dust: bool,
}

/// While the node is pressed: its `active` look comes and goes in `timing`, or as a `change` does
/// where that is none, and `ripple` spreads from where it was pressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Press {
    pub timing: Timing,
    pub ripple: Option<Ripple>,
}

/// The mark of a press: the background of `style`, spreading over the node and fading in `timing`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Ripple {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<StyleId>,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub timing: Timing,
}

/// Over and over while the node shows, a round of `timing` at a time: from its own look to `pose`, and
/// back again where it `alternate`s, or a `light` going over the words it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repeat {
    pub pose: Pose,
    pub timing: Timing,
    pub alternate: bool,
    pub light: Option<Light>,
}

/// A light over words, which are drawn at `rest` of their opacity where it is not and whole at its
/// middle, `reach` pixels from where it has faded out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Light {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub rest: f32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub reach: f32,
}

/// As the node stands elsewhere than in the frame before: from the box it had to the one it has. With
/// a `name` it is the node that had the name, wherever in the tree that stood, and `slides` has it go
/// as well where it is only laid elsewhere, which a node with no name always does. `line` keeps one
/// line of words at the size it is read, and `above` draws it over everything of its view on its way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Moves {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub timing: Timing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slides: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub line: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub above: bool,
}

/// As far between the node's own look and `pose` as what it follows says, with no render: one of the
/// others. A host that knows none of them draws the node in its own look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Follows {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub pose: Pose,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<Scroll>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<LiveTrack>,
    /// The video or the picture that plays under this id, the nearest one: at its beginning the node has its own
    /// look, at its end the pose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plays: Option<ElementIdWire>,
}

/// How far the scroller `of` names, or the one the node stands in, is from its top: whole after
/// `distance` pixels, or at its end. With `from_pose` the pose is the look at the top.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Scroll {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<ElementIdWire>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<f32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub from_pose: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Pose {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate_turns: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translate: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Timing {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub duration_ms: u32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub delay_ms: u32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub curve: Curve,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Curve {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bezier: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spring_damping: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
}

crate::codec::sparse!(Ripple);
crate::codec::sparse!(Light);
crate::codec::sparse!(Moves);
crate::codec::sparse!(Follows);
crate::codec::sparse!(Scroll);
crate::codec::sparse!(Pose);
crate::codec::sparse!(Timing);
crate::codec::sparse!(Curve);

impl Motion {
    pub(crate) fn style_slots(&mut self) -> impl Iterator<Item = &mut StyleId> {
        let ripple = (self.press.iter_mut())
            .filter_map(|press| press.ripple.as_mut())
            .filter_map(|ripple| ripple.style.as_mut());
        let poses = [
            self.enter.as_mut().map(|enter| &mut enter.pose),
            self.exit.as_mut().map(|exit| &mut exit.pose),
            self.repeat.as_mut().map(|repeat| &mut repeat.pose),
            self.follows.as_mut().map(|follows| &mut follows.pose),
        ];
        let poses = poses.into_iter().flatten();
        poses.filter_map(|pose| pose.style.as_mut()).chain(ripple)
    }

    pub(crate) fn sanitize(&mut self) {
        if let Some(enter) = &mut self.enter {
            enter.pose.sanitize();
            enter.timing.curve.sanitize();
        }
        if let Some(exit) = &mut self.exit {
            exit.pose.sanitize();
            exit.timing.curve.sanitize();
        }
        for timing in [&mut self.change, &mut self.height].into_iter().flatten() {
            timing.curve.sanitize();
        }
        if let Some(press) = &mut self.press {
            press.timing.curve.sanitize();
            if let Some(ripple) = &mut press.ripple {
                ripple.timing.curve.sanitize();
            }
        }
        if let Some(repeat) = &mut self.repeat {
            repeat.pose.sanitize();
            repeat.timing.curve.sanitize();
            if let Some(light) = &mut repeat.light {
                light.rest = crate::finite(light.rest).clamp(0., 1.);
                light.reach = crate::finite(light.reach).max(0.);
            }
        }
        if let Some(moves) = &mut self.moves {
            moves.timing.curve.sanitize();
        }
        if let Some(follows) = &mut self.follows {
            follows.pose.sanitize();
            if let Some(scroll) = &mut follows.scroll {
                scroll.distance = scroll.distance.map(crate::finite);
            }
        }
    }
}

impl Pose {
    fn sanitize(&mut self) {
        let values = self
            .scale
            .iter_mut()
            .chain(self.rotate_turns.iter_mut())
            .chain(self.translate.iter_mut().flatten());
        for value in values {
            *value = crate::finite(*value);
        }
    }
}

impl Curve {
    fn sanitize(&mut self) {
        let values = self
            .bezier
            .iter_mut()
            .flatten()
            .chain(self.spring_damping.iter_mut());
        for value in values {
            *value = crate::finite(*value);
        }
    }
}

#[cfg(test)]
mod tests;
