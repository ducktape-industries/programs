//! A node's motion as the wire at level 102 declared it: what a view built then sends.
use crate::methods::LiveTrack;
use crate::motion::{Pose, Timing};
use serde::{Deserialize, Serialize};
use std::ops::Not;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub(super) struct Motion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) enter: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) exit: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) change: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) press: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) repeat: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) layout: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) shared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) light: Option<Light>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) goes: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) height: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ripple: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) scrolled: Option<Scrolled>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) dust: Option<Timing>,
    #[serde(skip_serializing_if = "Not::not")]
    pub(super) later: bool,
    #[serde(skip_serializing_if = "Not::not")]
    pub(super) line: bool,
    #[serde(skip_serializing_if = "Not::not")]
    pub(super) over: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) voice: Option<Voiced>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub(super) struct Leg {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) pose: Pose,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) timing: Timing,
    #[serde(skip_serializing_if = "Not::not")]
    pub(super) alternate: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub(super) struct Light {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) rest: f32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) reach: f32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) timing: Timing,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub(super) struct Scrolled {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) of: Option<crate::ElementIdWire>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) over: Option<f32>,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) pose: Pose,
    #[serde(skip_serializing_if = "Not::not")]
    pub(super) leaves: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub(super) struct Voiced {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) track: Option<LiveTrack>,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub(super) pose: Pose,
}

crate::codec::sparse!(Motion);
crate::codec::sparse!(Leg);
crate::codec::sparse!(Light);
crate::codec::sparse!(Scrolled);
crate::codec::sparse!(Voiced);
