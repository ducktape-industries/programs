//! A thing handed from one place to another: it flies along a low arc and is gone once it lands. A
//! pose moves along one curve, so an arc is two poses that undo one another, one ahead of the other.
use view::design::{ARRIVE, LEAVE, along, clears_from, comes_from};
use view::motion::{Pose, Timing};
use view::prelude::*;
use view::{Div, Stateful, StyleRefinement};

const ACROSS: [f32; 4] = [0.45, 0.0, 0.35, 1.0];
const LAGS: [f32; 4] = [0.7, 0.0, 0.3, 0.8];
const LEADS: [f32; 4] = [0.5, 0.1, 0.05, 1.0];
const ARC_HEIGHT: f32 = 22.;
const FADES_MS: u32 = 160;

pub(crate) const FLIGHT: Timing = along(700, 0, ACROSS);

fn from(id: &'static str, by: [f32; 2], timing: Timing, holds: impl IntoElement) -> Stateful<Div> {
    let away = Pose {
        translate: Some(by),
        ..Default::default()
    };
    div().id(id).motion(comes_from(away, timing)).child(holds)
}

pub(crate) fn flies(across: f32, carried: impl IntoElement) -> Stateful<Div> {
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
    let half = |curve| along(FLIGHT.duration_ms, 0, curve);
    let falls = from("falls", [0., 2. * ARC_HEIGHT], half(LEADS), carried);
    let rises = from("rises", [0., -2. * ARC_HEIGHT], half(LAGS), falls);
    from("flies", [-across, 0.], FLIGHT, rises)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at([x1, y1, x2, y2]: [f32; 4], time: f32) -> f32 {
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
            let left = |curve| 1. - at(curve, time);
            2. * ARC_HEIGHT * (left(LAGS) - left(LEADS))
        };
        assert!(height(0.).abs() < 0.1 && height(1.).abs() < 0.1);
        let midway = (0..=100).map(|step| height(step as f32 / 100.));
        let highest = midway.fold(0., f32::max);
        assert!((highest - ARC_HEIGHT).abs() < 2., "{highest}");
    }
}
