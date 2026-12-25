//! A line drawn from left to right as a pen would the first time it shows, the pen's dot on it. The
//! host moves a node along one curve and never along a line, so the dot is a run of its places, one
//! below another and as wide as the plot, moved behind a box as large as it.
use super::curve::come;
use super::motion::LAST_TO_WAIT;
use super::{comes_from, wipes_in};
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::{self, Curve, Timing};
use crate::{Div, Stateful};
use gpui::{Pixels, StyleRefinement};

const PLACE_MS: u32 = 25;
const PIECES: usize = 12;
const SPARK: [f32; 2] = [54., 20.];
const SPARK_ROOM: f32 = 4.;

const PEN: [f32; 4] = [0.35, 0.0, 0.2, 1.0];

pub const DRAWS: Timing = pen(1100);
const SPARKS: Timing = pen(800);
const SPARK_STAGGER_MS: u32 = 90;

pub fn sparks_in_turn(turn: usize) -> Timing {
    Timing {
        delay_ms: SPARK_STAGGER_MS * turn.min(LAST_TO_WAIT) as u32,
        ..SPARKS
    }
}

const fn pen(duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms: 0,
        curve: Curve {
            bezier: Some(PEN),
            spring_damping: None,
            steps: None,
        },
    }
}

/// How a line is drawn: its colour, its width, the dot at its end and the ground around the dot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub tone: Hsla,
    pub width: f32,
    pub dot: f32,
    pub halo: Option<(f32, Hsla)>,
}

pub fn bent(points: &[[f32; 2]]) -> Vec<wire::CanvasSegment> {
    let first = points
        .first()
        .map(|first| wire::CanvasSegment::Move(*first));
    let pieces = points.windows(2).map(|pair| {
        let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
        let middle = (x0 + x1) / 2.;
        wire::CanvasSegment::Bezier {
            a: [middle, y0],
            b: [middle, y1],
            end: [x1, y1],
        }
    });
    first.into_iter().chain(pieces).collect()
}

fn on_the_curve(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let pieces = points.windows(2).flat_map(|pair| {
        let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
        (1..=PIECES).map(move |piece| {
            let u = piece as f32 / PIECES as f32;
            let left = 1. - u;
            let bend = 3. * left * u / 2.;
            let across = bend + u * u * u;
            let rise = 3. * left * u * u + u * u * u;
            [x0 + (x1 - x0) * across, y0 + (y1 - y0) * rise]
        })
    });
    points.first().copied().into_iter().chain(pieces).collect()
}

fn place_at(curve: &[[f32; 2]], across: f32) -> [f32; 2] {
    let next = curve.partition_point(|[x, _]| *x < across);
    let (Some(after), Some(before)) = (
        curve.get(next).or(curve.last()),
        curve.get(next.saturating_sub(1)),
    ) else {
        return [0., 0.];
    };
    let wide = after[0] - before[0];
    let share = match wide > 0. {
        true => ((across - before[0]) / wide).clamp(0., 1.),
        false => 1.,
    };
    [
        before[0] + wide * share,
        before[1] + (after[1] - before[1]) * share,
    ]
}

fn dot(at: [f32; 2], ink: Ink) -> impl Iterator<Item = wire::CanvasCommand> {
    let circle = move |radius: f32, tone: Hsla| wire::CanvasCommand::Draw {
        shape: wire::CanvasShape::Circle { center: at, radius },
        fill: Some(tone),
        even_odd: false,
        stroke: None,
    };
    let halo = ink.halo.map(|(radius, ground)| circle(radius, ground));
    halo.into_iter().chain([circle(ink.dot, ink.tone)])
}

fn line(points: &[[f32; 2]], ink: Ink) -> wire::CanvasCommand {
    wire::CanvasCommand::Draw {
        shape: wire::CanvasShape::Path(bent(points)),
        fill: None,
        even_odd: false,
        stroke: Some(wire::CanvasStroke {
            color: ink.tone,
            width: ink.width,
            cap: wire::CanvasLineCap::Round,
            join: wire::CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    }
}

fn pen_at_each_place(
    points: &[[f32; 2]],
    [wide, high]: [f32; 2],
    ink: Ink,
    timing: Timing,
) -> Stateful<Div> {
    let curve = on_the_curve(points);
    let (first, last) = (
        curve.first().map_or(0., |point| point[0]),
        curve.last().map_or(0., |point| point[0]),
    );
    let bezier = timing.curve.bezier.unwrap_or(PEN);
    let places = timing.duration_ms.div_ceil(PLACE_MS);
    let dots = (0..=places).flat_map(|place| {
        let come = come(bezier, place as f32 / places as f32);
        let [x, y] = place_at(&curve, first + (last - first) * come);
        dot([x, y + high * place as f32], ink)
    });
    let mut begins = StyleRefinement::default();
    begins.inset.top = Some(px(0.).into());
    let pose = Pose {
        style: Some(begins),
        ..Default::default()
    };
    let steps = Timing {
        curve: Curve {
            bezier: None,
            spring_damping: None,
            steps: Some(places),
        },
        ..timing
    };
    let run = div()
        .id("places")
        .absolute()
        .left_0()
        .top(px(-high * places as f32))
        .motion(comes_from(pose, steps))
        .child(
            canvas()
                .w(px(wide))
                .h(px(high * (places + 1) as f32))
                .draw(dots),
        );
    div()
        .id("pen")
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(run)
}

fn wiped(points: &[[f32; 2]], [wide, high]: [f32; 2], ink: Ink, timing: Timing) -> Div {
    let ends = |point: Option<&[f32; 2]>| point.map_or(0., |point| point[0]);
    let begins = ends(points.first()) - ink.width;
    let span = ends(points.last()) + ink.width - begins;
    let plot = canvas()
        .absolute()
        .top_0()
        .left(px(-begins))
        .w(px(wide))
        .h(px(high))
        .draw([line(points, ink)]);
    div()
        .absolute()
        .top_0()
        .left(px(begins))
        .w(px(span))
        .h(px(high))
        .child(wipes_in("line", plot, timing))
}

pub fn trail(
    id: impl Into<ElementId>,
    points: &[[f32; 2]],
    area: [f32; 2],
    ink: Ink,
    timing: Option<Timing>,
) -> Stateful<Div> {
    let [wide, high] = area;
    let drawn = div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .w(px(wide))
        .h(px(high));
    match timing.filter(|_| points.len() > 1) {
        Some(timing) => drawn
            .child(wiped(points, area, ink, timing.clone()))
            .child(pen_at_each_place(points, area, ink, timing)),
        None => {
            let stroke = (points.len() > 1).then(|| line(points, ink));
            let stands = points.last().map(|last| dot(*last, ink));
            let commands = stroke.into_iter().chain(stands.into_iter().flatten());
            drawn.child(canvas().w(px(wide)).h(px(high)).draw(commands))
        }
    }
}

fn spread(values: &[f64], [wide, high]: [f32; 2], room: f32) -> Vec<[f32; 2]> {
    let top = values.iter().copied().fold(f64::MIN, f64::max);
    let foot = values.iter().copied().fold(f64::MAX, f64::min);
    let range = match top > foot {
        true => top - foot,
        false => 1.,
    };
    let last = values.len().saturating_sub(1).max(1) as f32;
    let place = |(at, value): (usize, &f64)| {
        let rise = ((value - foot) / range) as f32;
        [
            room + (wide - 2. * room) * at as f32 / last,
            high - room - (high - 2. * room) * rise,
        ]
    };
    values.iter().enumerate().map(place).collect()
}

pub fn spark(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    values: &[f64],
    tone: Hsla,
    timing: Option<Timing>,
) -> Stateful<Div> {
    let area = SPARK.map(|side| side + 2. * SPARK_ROOM);
    let ink = Ink {
        tone,
        width: 2.,
        dot: 3.,
        halo: None,
    };
    let points = spread(values, area, SPARK_ROOM);
    let [wide, high]: [Pixels; 2] = area.map(px);
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(label)
        .relative()
        .flex_none()
        .w(wide)
        .h(high)
        .child(trail("trail", &points, area, ink, timing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_rises_from_its_lowest_value_to_its_highest() {
        let points = spread(&[2., 6., 4.], [60., 20.], 0.);
        assert_eq!(points, [[0., 20.], [30., 0.], [60., 10.]]);
        assert_eq!(spread(&[3., 3.], [10., 20.], 0.), [[0., 20.], [10., 20.]]);
        assert_eq!(spread(&[], [10., 20.], 0.), Vec::<[f32; 2]>::new());
    }

    #[test]
    fn the_lines_of_a_list_are_drawn_in_turn_and_no_list_is_drawn_for_longer_than_its_first_rows() {
        let begins = [0, 1, 10, 11, 1_000].map(|turn| sparks_in_turn(turn).delay_ms);
        assert_eq!(begins, [0, 90, 900, 900, 900]);
    }

    #[test]
    fn a_line_being_drawn_is_no_wider_than_its_plot() {
        let ink = Ink {
            tone: gpui::black(),
            width: 2.,
            dot: 3.,
            halo: None,
        };
        let points = [[10., 100.], [290., 20.]];
        let (line, styles, dense) = crate::testing::lower(|_: &mut crate::Context<()>| {
            trail("line", &points, [300., 140.], ink, Some(DRAWS))
        });
        crate::testing::assert_fits(&line, &styles, &dense, 300., &crate::design::TOUCH);
    }

    #[test]
    fn the_pens_dot_stands_on_the_line_wherever_it_is() {
        let curve = on_the_curve(&[[0., 0.], [10., 20.], [20., 0.]]);
        assert_eq!(place_at(&curve, 0.), [0., 0.]);
        assert_eq!(place_at(&curve, 10.), [10., 20.]);
        assert_eq!(place_at(&curve, 20.), [20., 0.]);
        let [x, y] = place_at(&curve, 5.);
        assert!((x - 5.).abs() < 0.001);
        assert!((y - 10.).abs() < 0.2, "halfway up at half the way: {y}");
        assert_eq!(place_at(&[], 4.), [0., 0.]);
    }
}
