//! A curve worked out ahead of the host that plays it: how far it has come at a moment, and the
//! timing of one stretch of it, so parts that each play their own stretch move as one.
use crate::wire::{Curve, Timing};

const HALVINGS: u32 = 24;

fn along([first, second]: [f32; 2], u: f32) -> f32 {
    let left = 1. - u;
    3. * left * left * u * first + 3. * left * u * u * second + u * u * u
}

fn axes([x1, y1, x2, y2]: [f32; 4]) -> ([f32; 2], [f32; 2]) {
    ([x1, x2], [y1, y2])
}

fn at_which(axis: [f32; 2], reaches: f32) -> f32 {
    let halved = (0..HALVINGS).fold((0., 1.), |(low, high), _| {
        let middle = (low + high) / 2.;
        match along(axis, middle) < reaches {
            true => (middle, high),
            false => (low, middle),
        }
    });
    halved.1
}

pub(super) fn come(bezier: [f32; 4], passed: f32) -> f32 {
    let (time, way) = axes(bezier);
    match passed {
        passed if passed <= 0. => 0.,
        passed if passed >= 1. => 1.,
        passed => along(way, at_which(time, passed)),
    }
}

fn between([first, second]: [f32; 2], from: f32, to: f32) -> [f32; 2] {
    let points = [0., first, second, 1.];
    let blossom = |u: f32, v: f32, w: f32| {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let once = [0, 1, 2].map(|at| mix(points[at], points[at + 1], u));
        let twice = [0, 1].map(|at| mix(once[at], once[at + 1], v));
        mix(twice[0], twice[1], w)
    };
    let (begins, ends) = (blossom(from, from, from), blossom(to, to, to));
    let whole = (ends - begins).max(f32::EPSILON);
    [blossom(from, from, to), blossom(from, to, to)].map(|point| (point - begins) / whole)
}

pub(super) fn stretch(timing: &Timing, bezier: [f32; 4], from: f32, to: f32) -> Timing {
    let (time, way) = axes(bezier);
    let ends = [from, to].map(|share| match share {
        share if share <= 0. => 0.,
        share if share >= 1. => 1.,
        share => at_which(way, share),
    });
    let [begins, stops] = ends.map(|u| along(time, u));
    let [x1, x2] = between(time, ends[0], ends[1]);
    let [y1, y2] = between(way, ends[0], ends[1]);
    let long = timing.duration_ms as f32;
    Timing {
        duration_ms: ((stops - begins) * long).round() as u32,
        delay_ms: timing.delay_ms + (begins * long).round() as u32,
        curve: Curve {
            bezier: Some([x1, y1, x2, y2]),
            spring_damping: None,
            steps: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNS: [f32; 4] = [0.3, 0.0, 0.1, 1.0];

    fn whole() -> Timing {
        Timing {
            duration_ms: 900,
            delay_ms: 40,
            curve: Curve {
                bezier: Some(TURNS),
                spring_damping: None,
                steps: None,
            },
        }
    }

    #[test]
    fn stretches_follow_one_another_and_fill_the_whole_time() {
        let cuts = [0., 0.46, 0.5, 0.7, 0.88, 1.];
        let stretches: Vec<Timing> = cuts
            .windows(2)
            .map(|pair| stretch(&whole(), TURNS, pair[0], pair[1]))
            .collect();
        let mut at = 40;
        for one in &stretches {
            assert!(
                one.delay_ms.abs_diff(at) <= 1,
                "{} after {at}",
                one.delay_ms
            );
            at = one.delay_ms + one.duration_ms;
        }
        assert!(at.abs_diff(940) <= 1, "{at}");
    }

    #[test]
    fn a_stretch_comes_as_far_as_the_whole_does_at_each_moment_in_it() {
        let (from, to) = (0.46, 0.7);
        let part = stretch(&whole(), TURNS, from, to);
        let bezier = part.curve.bezier.expect("a stretch is a bezier");
        for tenth in 1..10 {
            let passed = tenth as f32 / 10.;
            let of_part = from + (to - from) * come(bezier, passed);
            let begins = part.delay_ms as f32 - 40.;
            let moment = (begins + passed * part.duration_ms as f32) / 900.;
            let of_whole = come(TURNS, moment);
            assert!(
                (of_part - of_whole).abs() < 0.01,
                "{of_part} beside {of_whole} at {passed}"
            );
        }
    }
}
