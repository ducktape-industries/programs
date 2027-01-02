//! The duck and the cattails as outlines, traced from photographs into the drawings of `art/`.
use std::sync::OnceLock;

use view::wire::CanvasSegment;

type Outline = Vec<[f32; 2]>;

const SCALE: f32 = 0.5;
const ROWS_PER_POINT: f32 = 2.;

#[derive(Clone, Copy, Default)]
pub struct Wind(pub f32);

impl Wind {
    fn shift(self, y: f32) -> f32 {
        -y * self.0
    }
}

type Row = Vec<std::ops::Range<f32>>;

struct Silhouette {
    top: i32,
    rows: Vec<Row>,
}

impl Silhouette {
    fn of(parts: &[&[Outline]]) -> Self {
        let corners = parts.iter().flat_map(|part| part.iter().flatten());
        let (top, bottom) = corners.fold((0., 0.), |(top, bottom): (f32, f32), [_, y]| {
            (top.min(*y), bottom.max(*y))
        });
        let top = (top * ROWS_PER_POINT).floor() as i32;
        let bottom = (bottom * ROWS_PER_POINT).ceil() as i32;
        let mut rows = vec![Row::new(); (bottom - top) as usize];
        for (index, spans) in rows.iter_mut().enumerate() {
            let y = ((top + index as i32) as f32 + 0.5) / ROWS_PER_POINT;
            for part in parts {
                let mut crossings = Vec::new();
                for outline in *part {
                    let mut previous = outline[outline.len() - 1];
                    for &[x, down] in outline {
                        let [last_x, last_y] = previous;
                        if (down > y) != (last_y > y) {
                            crossings.push(last_x + (x - last_x) * (y - last_y) / (down - last_y));
                        }
                        previous = [x, down];
                    }
                }
                crossings.sort_unstable_by(f32::total_cmp);
                spans.extend(crossings.chunks_exact(2).map(|pair| pair[0]..pair[1]));
            }
        }
        Self { top, rows }
    }

    fn meets(&self, other: &Self, ahead: f32, below: f32, wind: Wind) -> bool {
        let start = other.top + (below * ROWS_PER_POINT).round() as i32 - self.top;
        let left = self.rows.iter().skip(start.max(0) as usize);
        let right = other.rows.iter().enumerate().skip((-start).max(0) as usize);
        left.zip(right).any(|(duck, (row, reeds))| {
            let y = ((other.top + row as i32) as f32 + 0.5) / ROWS_PER_POINT;
            let ahead = ahead + wind.shift(y);
            duck.iter().any(|a| {
                reeds
                    .iter()
                    .any(|b| a.start < ahead + b.end && a.end > ahead + b.start)
            })
        })
    }
}

/// One thing at one moment, in points from the place on the ground where it stands.
pub struct Shape {
    wide_enough_for_letters: Vec<Outline>,
    too_thin_for_letters: Vec<Outline>,
    pub eye: Option<[f32; 2]>,
    silhouette: Silhouette,
    left: f32,
    right: f32,
}

impl Shape {
    pub fn meets(&self, other: &Self, ahead: f32, below: f32, wind: Wind) -> bool {
        let lean = wind.shift(other.silhouette.top as f32 / ROWS_PER_POINT);
        self.right > ahead + other.left + lean.min(0.)
            && self.left < ahead + other.right + lean.max(0.)
            && self.silhouette.meets(&other.silhouette, ahead, below, wind)
    }

    pub fn wide_enough_for_letters(&self, at: [f32; 2]) -> Vec<CanvasSegment> {
        stood(&self.wide_enough_for_letters, at, Wind::default())
    }

    pub fn too_thin_for_letters(&self, at: [f32; 2], wind: Wind) -> Vec<CanvasSegment> {
        stood(&self.too_thin_for_letters, at, wind)
    }
}

fn stood(outlines: &[Outline], [x, y]: [f32; 2], wind: Wind) -> Vec<CanvasSegment> {
    let mut path = Vec::with_capacity(outlines.iter().map(|outline| outline.len() + 1).sum());
    for outline in outlines {
        path.extend(outline.iter().enumerate().map(|(nth, [along, down])| {
            let to = [x + along + wind.shift(*down), y + down];
            match nth {
                0 => CanvasSegment::Move(to),
                _ => CanvasSegment::Line(to),
            }
        }));
        path.push(CanvasSegment::Close);
    }
    path
}

/// A drawing of `art/`, read once.
pub struct Drawing {
    svg: &'static str,
    read: OnceLock<Shape>,
}

impl Drawing {
    const fn new(svg: &'static str) -> Self {
        Self {
            svg,
            read: OnceLock::new(),
        }
    }

    pub fn shape(&self) -> &Shape {
        self.read.get_or_init(|| {
            let wide = outlines(self.svg, "lit");
            let thin = outlines(self.svg, "thin");
            let corners = wide.iter().chain(&thin).flatten();
            let (left, right) = corners.fold((0., 0.), |(left, right): (f32, f32), [x, _]| {
                (left.min(*x), right.max(*x))
            });
            Shape {
                left,
                right,
                silhouette: Silhouette::of(&[&wide, &thin]),
                wide_enough_for_letters: wide,
                too_thin_for_letters: thin,
                eye: eye(self.svg),
            }
        })
    }
}

fn points_from_tenths(said: &str) -> f32 {
    said.parse::<f32>().expect("a drawing is made of numbers") * SCALE / 10.
}

fn said<'a>(svg: &'a str, part: &str, attribute: &str) -> Option<&'a str> {
    let (_, part) = svg.split_once(&format!("id=\"{part}\""))?;
    let (_, value) = part.split_once(&format!(" {attribute}=\""))?;
    value.split_once('"').map(|(value, _)| value)
}

fn outlines(svg: &str, part: &str) -> Vec<Outline> {
    let corner = |said: &str| {
        let (x, y) = said.split_once(' ').expect("a corner is two numbers");
        [points_from_tenths(x), points_from_tenths(y)]
    };
    (said(svg, part, "d").into_iter())
        .flat_map(|drawn| drawn.split('M').skip(1))
        .map(|outline| {
            outline
                .trim_end_matches('Z')
                .split('L')
                .map(corner)
                .collect()
        })
        .collect()
}

fn eye(svg: &str) -> Option<[f32; 2]> {
    Some([said(svg, "eye", "cx")?, said(svg, "eye", "cy")?].map(points_from_tenths))
}

pub static STANDS: Drawing = Drawing::new(include_str!("../art/stands.svg"));
pub static RUNS: [Drawing; 6] = [
    Drawing::new(include_str!("../art/runs-1.svg")),
    Drawing::new(include_str!("../art/runs-2.svg")),
    Drawing::new(include_str!("../art/runs-3.svg")),
    Drawing::new(include_str!("../art/runs-4.svg")),
    Drawing::new(include_str!("../art/runs-5.svg")),
    Drawing::new(include_str!("../art/runs-6.svg")),
];
pub static FLIES: [Drawing; 3] = [
    Drawing::new(include_str!("../art/flies-1.svg")),
    Drawing::new(include_str!("../art/flies-2.svg")),
    Drawing::new(include_str!("../art/flies-3.svg")),
];
pub static STUMBLES: Drawing = Drawing::new(include_str!("../art/stumbles.svg"));
pub static LIES: Drawing = Drawing::new(include_str!("../art/lies.svg"));
pub static CATTAIL: Drawing = Drawing::new(include_str!("../art/cattail.svg"));
pub static CATTAILS: Drawing = Drawing::new(include_str!("../art/cattails.svg"));

#[cfg(test)]
mod tests {
    use super::*;

    fn ducks() -> impl Iterator<Item = &'static Drawing> {
        ([&STANDS, &STUMBLES, &LIES].into_iter())
            .chain(&RUNS)
            .chain(&FLIES)
    }

    fn reaches(outlines: &[Outline]) -> f32 {
        let corners = outlines.iter().flatten();
        corners.fold(0., |most, [x, y]| x.abs().max(y.abs()).max(most))
    }

    #[test]
    fn every_drawing_reads_as_outlines_about_the_size_of_a_duck() {
        for duck in ducks() {
            let shape = duck.shape();
            let (wide, thin) = (&shape.wide_enough_for_letters, &shape.too_thin_for_letters);
            assert!((40. ..60.).contains(&reaches(wide)), "{}", reaches(wide));
            assert!(wide.iter().chain(thin).all(|outline| outline.len() > 2));
        }
        for cattails in [&CATTAIL, &CATTAILS] {
            assert!((20. ..40.).contains(&reaches(&cattails.shape().too_thin_for_letters)));
        }
    }

    #[test]
    fn the_wind_can_bring_a_tip_into_contact_but_not_above_its_height() {
        let toe = Silhouette::of(&[&[vec![[0., -1.], [2., -1.], [2., 0.], [0., 0.]]]]);
        let reed = Silhouette::of(&[&[vec![[0., -30.], [1., -30.], [1., 0.], [0., 0.]]]]);
        let toward = Wind(-0.08);
        assert!(!toe.meets(&reed, 4., 29., Wind::default()));
        assert!(toe.meets(&reed, 4., 29., toward));
        assert!(!toe.meets(&reed, 4., 30., toward));
        assert!(!toe.meets(&reed, 4., 0., toward));
    }

    #[test]
    fn a_duck_that_is_up_has_its_eye_open() {
        for duck in ducks() {
            let is_open = !std::ptr::eq(duck, &LIES);
            assert_eq!(duck.shape().eye.is_some(), is_open);
        }
    }

    #[test]
    fn an_outline_is_drawn_where_the_thing_stands_and_closed() {
        let outline = vec![vec![[0., 0.], [2., 0.], [2., -3.]]];
        assert_eq!(
            stood(&outline, [10., 20.], Wind::default()),
            [
                CanvasSegment::Move([10., 20.]),
                CanvasSegment::Line([12., 20.]),
                CanvasSegment::Line([12., 17.]),
                CanvasSegment::Close,
            ]
        );
    }
}
