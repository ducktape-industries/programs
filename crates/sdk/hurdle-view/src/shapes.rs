//! The duck and the cattails as outlines, traced from photographs into the drawings of `art/`.
use std::sync::OnceLock;

use view::wire::CanvasSegment;

type Outline = Vec<[f32; 2]>;

/// One thing at one moment, in points from the place on the ground where it stands.
pub struct Shape {
    wide_enough_for_letters: Vec<Outline>,
    too_thin_for_letters: Vec<Outline>,
    pub eye: Option<[f32; 2]>,
}

impl Shape {
    pub fn wide_enough_for_letters(&self, at: [f32; 2]) -> Vec<CanvasSegment> {
        stood(&self.wide_enough_for_letters, at)
    }

    pub fn too_thin_for_letters(&self, at: [f32; 2]) -> Vec<CanvasSegment> {
        stood(&self.too_thin_for_letters, at)
    }
}

fn stood(outlines: &[Outline], [x, y]: [f32; 2]) -> Vec<CanvasSegment> {
    let mut path = Vec::with_capacity(outlines.iter().map(|outline| outline.len() + 1).sum());
    for outline in outlines {
        path.extend(outline.iter().enumerate().map(|(nth, [along, down])| {
            let to = [x + along, y + down];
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
        self.read.get_or_init(|| Shape {
            wide_enough_for_letters: outlines(self.svg, "lit"),
            too_thin_for_letters: outlines(self.svg, "thin"),
            eye: eye(self.svg),
        })
    }
}

fn points_from_tenths(said: &str) -> f32 {
    said.parse::<f32>().expect("a drawing is made of numbers") / 10.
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
            assert!((80. ..120.).contains(&reaches(wide)), "{}", reaches(wide));
            assert!(wide.iter().chain(thin).all(|outline| outline.len() > 2));
        }
        for cattails in [&CATTAIL, &CATTAILS] {
            assert!((40. ..80.).contains(&reaches(&cattails.shape().too_thin_for_letters)));
        }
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
            stood(&outline, [10., 20.]),
            [
                CanvasSegment::Move([10., 20.]),
                CanvasSegment::Line([12., 20.]),
                CanvasSegment::Line([12., 17.]),
                CanvasSegment::Close,
            ]
        );
    }
}
