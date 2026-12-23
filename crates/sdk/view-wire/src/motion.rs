//! How a node moves: as it enters, leaves, changes look, is pressed, repeats, or moves in its
//! layout. Every struct is sparse, so a host before this skips it and draws the node still,
//! and a key a later build adds is stepped over. The host plays it; the view never waits on it.
use crate::StyleId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Motion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub press: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Leg>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<Timing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<Light>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Light {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub rest: f32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub reach: f32,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub timing: Timing,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Leg {
    #[serde(skip_serializing_if = "crate::is_default")]
    pub pose: Pose,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub timing: Timing,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alternate: bool,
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

crate::codec::sparse!(Motion);
crate::codec::sparse!(Light);
crate::codec::sparse!(Leg);
crate::codec::sparse!(Pose);
crate::codec::sparse!(Timing);
crate::codec::sparse!(Curve);

impl Motion {
    pub(crate) fn style_slots(&mut self) -> impl Iterator<Item = &mut StyleId> {
        [&mut self.enter, &mut self.exit, &mut self.repeat]
            .into_iter()
            .flatten()
            .filter_map(|leg| leg.pose.style.as_mut())
    }

    pub(crate) fn sanitize(&mut self) {
        for leg in [&mut self.enter, &mut self.exit, &mut self.repeat]
            .into_iter()
            .flatten()
        {
            leg.pose.sanitize();
            leg.timing.curve.sanitize();
        }
        for timing in [&mut self.change, &mut self.press, &mut self.layout]
            .into_iter()
            .flatten()
        {
            timing.curve.sanitize();
        }
        if let Some(light) = &mut self.light {
            light.rest = crate::finite(light.rest).clamp(0., 1.);
            light.reach = crate::finite(light.reach).max(0.);
            light.timing.curve.sanitize();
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
mod tests {
    use super::*;

    #[test]
    fn sanitize_makes_every_float_finite() {
        let leg = Leg {
            pose: Pose {
                style: None,
                scale: Some(f32::NAN),
                rotate_turns: Some(f32::INFINITY),
                translate: Some([f32::NEG_INFINITY, 2.0]),
            },
            timing: Timing {
                duration_ms: 200,
                delay_ms: 0,
                curve: Curve {
                    bezier: Some([f32::NAN, 0.7, 0.1, 1.0]),
                    spring_damping: Some(f32::NAN),
                    steps: None,
                },
            },
            alternate: false,
        };
        let mut motion = Motion {
            enter: Some(leg),
            light: Some(Light {
                rest: f32::NAN,
                reach: f32::INFINITY,
                ..Default::default()
            }),
            ..Default::default()
        };
        motion.sanitize();
        let light = motion.light.unwrap();
        let leg = motion.enter.unwrap();
        let floats = [
            leg.pose.scale.unwrap(),
            leg.pose.rotate_turns.unwrap(),
            leg.pose.translate.unwrap()[0],
            leg.timing.curve.bezier.unwrap()[0],
            leg.timing.curve.spring_damping.unwrap(),
            light.rest,
            light.reach,
        ];
        assert!(floats.iter().all(|value| value.is_finite()), "{floats:?}");
    }

    #[test]
    fn a_pose_style_is_a_style_slot() {
        let mut motion = Motion {
            exit: Some(Leg {
                pose: Pose {
                    style: Some(StyleId(3)),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ..Default::default()
        };
        let slots: Vec<StyleId> = motion.style_slots().map(|style| *style).collect();
        assert_eq!(slots, vec![StyleId(3)]);
    }
}
