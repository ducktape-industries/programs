//! What took something gives once under its weight. A pose moves along one curve, so a bump is two
//! poses that undo one another, one ahead of the other.
use super::motion::comes_from;
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful};

const GIVES_BY: f32 = 0.75;
const BUMP: Timing = Timing {
    duration_ms: 380,
    delay_ms: 0,
    curve: along([1. / 3., 0., 2. / 3., 1. / 3.]),
};
const BUMP_LEADS: Curve = along([1. / 3., 2. / 3., 2. / 3., 1.]);

pub(super) const fn along(bezier: [f32; 4]) -> Curve {
    Curve {
        bezier: Some(bezier),
        spring_damping: None,
        steps: None,
    }
}

fn from(id: &'static str, pose: Pose, timing: Timing, holds: impl IntoElement) -> Stateful<Div> {
    div().id(id).motion(comes_from(pose, timing)).child(holds)
}

pub(super) fn moved(by: [f32; 2]) -> Pose {
    Pose {
        translate: Some(by),
        ..Default::default()
    }
}

fn scaled(by: f32) -> Pose {
    Pose {
        scale: Some(by),
        ..Default::default()
    }
}

pub fn bumps(delay_ms: u32, holds: impl IntoElement) -> Stateful<Div> {
    let settles = Timing { delay_ms, ..BUMP };
    let swells = Timing {
        curve: BUMP_LEADS,
        ..settles
    };
    let swells = from("swells", scaled(GIVES_BY), swells, holds);
    from("settles", scaled(1. / GIVES_BY), settles, swells).flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(curve: Curve, time: f32) -> f32 {
        let [x1, y1, x2, y2] = curve.bezier.expect("a bezier");
        let point = |a: f32, b: f32, s: f32| {
            3. * s * (1. - s).powi(2) * a + 3. * s * s * (1. - s) * b + s.powi(3)
        };
        let (mut low, mut high) = (0f32, 1f32);
        for _ in 0..30 {
            let middle = (low + high) / 2.;
            match point(x1, x2, middle) < time {
                true => low = middle,
                false => high = middle,
            }
        }
        point(y1, y2, low)
    }

    #[test]
    fn a_bump_starts_and_ends_at_its_own_size_and_only_swells() {
        let size = |time| {
            let grown = |from: f32, curve| from + (1. - from) * at(curve, time);
            grown(GIVES_BY, BUMP_LEADS) * grown(1. / GIVES_BY, BUMP.curve)
        };
        assert!((size(0.) - 1.).abs() < 0.01 && (size(1.) - 1.).abs() < 0.01);
        let sizes: Vec<f32> = (0..=20).map(|step| size(step as f32 / 20.)).collect();
        assert!(sizes.iter().all(|size| *size > 0.99), "{sizes:?}");
        assert!(sizes.iter().any(|size| *size > 1.15), "{sizes:?}");
    }
}
