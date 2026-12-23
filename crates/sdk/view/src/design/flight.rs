//! A thing handed from one place to another: it flies along a low arc, gone once it lands, and what
//! took it gives once under its weight. A pose moves along one curve, so an arc and a bump are each
//! two poses that undo one another, one ahead of the other.
use super::motion::comes_from;
use super::{ARRIVE, LEAVE, clears_from};
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful};
use gpui::StyleRefinement;

const ACROSS: [f32; 4] = [0.45, 0.0, 0.35, 1.0];
const LAGS: [f32; 4] = [0.7, 0.0, 0.3, 0.8];
const LEADS: [f32; 4] = [0.5, 0.1, 0.05, 1.0];
const ARC_HEIGHT: f32 = 22.;
const FADES_MS: u32 = 160;

pub const FLIGHT: Timing = Timing {
    duration_ms: 700,
    delay_ms: 0,
    curve: along(ACROSS),
};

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

pub fn flies(across: f32, carried: impl IntoElement) -> Stateful<Div> {
    let shown = StyleRefinement::default().opacity(1.);
    let lands = Timing {
        duration_ms: FADES_MS,
        delay_ms: FLIGHT.duration_ms - FADES_MS / 2,
        curve: LEAVE.curve,
    };
    let hidden = StyleRefinement::default().opacity(0.);
    let carried = div()
        .id("shows")
        .motion(clears_from(hidden, ARRIVE))
        .child(carried);
    let carried = div()
        .id("lands")
        .opacity(0.)
        .motion(clears_from(shown, lands))
        .child(carried);
    let (lags, leads) = (along(LAGS), along(LEADS));
    let half = |curve| Timing { curve, ..FLIGHT };
    let falls = from("falls", moved([0., 2. * ARC_HEIGHT]), half(leads), carried);
    let rises = from("rises", moved([0., -2. * ARC_HEIGHT]), half(lags), falls);
    from("flies", moved([-across, 0.]), FLIGHT, rises)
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
    fn a_flight_starts_and_lands_on_its_line_and_is_highest_midway() {
        let height = |time| {
            let left = |curve| 1. - at(along(curve), time);
            2. * ARC_HEIGHT * (left(LAGS) - left(LEADS))
        };
        assert!(height(0.).abs() < 0.1 && height(1.).abs() < 0.1);
        let midway = (0..=100).map(|step| height(step as f32 / 100.));
        let highest = midway.fold(0., f32::max);
        assert!((highest - ARC_HEIGHT).abs() < 2., "{highest}");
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
