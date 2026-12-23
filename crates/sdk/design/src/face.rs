//! The pattern a person with no picture wears, drawn from their name alone, so one person looks
//! the same on every screen and every device.
use crate::{Color, hex};

/// A deep tint over its pale ground, the same in the light theme and the dark one.
const TINTS: [(u32, u32); 8] = [
    (0xe5484d, 0xffd7d2),
    (0x3b82c4, 0xd3e7f8),
    (0x3e9b4f, 0xd6efd9),
    (0x7a4fd0, 0xe6ddf8),
    (0xd9480f, 0xffe0cc),
    (0x0e8c8c, 0xcdeeee),
    (0xb5327c, 0xf8d9ea),
    (0x8a6d00, 0xfbefb8),
];

/// The side the shapes are drawn in.
const SIDE: f32 = 40.;

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub ground: Color,
    pub ink: Color,
    /// The shapes as a one-colour SVG, cut to the face's own corners.
    pub shapes: String,
}

/// `name`'s pattern on a face whose corners round by `corner`, a share of its side: 0.5 is a disc.
pub fn pattern(name: &str, corner: f32) -> Pattern {
    let mut draws = Draws::of(name.trim());
    let (ink, ground) = draws.one_of(&TINTS);
    let shapes = match draws.below(4) {
        0 => cells(&mut draws),
        1 => discs(&mut draws),
        2 => waves(&mut draws),
        _ => hill(&mut draws),
    };
    let radius = SIDE * corner;
    let shapes = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {SIDE} {SIDE}\">\
         <clipPath id=\"f\"><rect width=\"{SIDE}\" height=\"{SIDE}\" rx=\"{radius:.2}\"/></clipPath>\
         <g clip-path=\"url(#f)\">{shapes}</g></svg>"
    );
    Pattern {
        ground: hex(ground),
        ink: hex(ink),
        shapes,
    }
}

pub fn ink(name: &str) -> Color {
    hex(Draws::of(name.trim()).one_of(&TINTS).0)
}

/// Five rows of five cells, the right half mirroring the left; every row has a cell and a gap.
fn cells(draws: &mut Draws) -> String {
    let mut path = String::new();
    for row in 0..5 {
        let filled = 1 + draws.below(6);
        for column in (0..3).filter(|column| filled >> column & 1 == 1) {
            let mirrored = 4 - column;
            let columns = if mirrored == column {
                vec![column]
            } else {
                vec![column, mirrored]
            };
            for column in columns {
                let (x, y) = (column * 8, row * 8);
                path += &format!("M{x} {y}h8v8h-8z");
            }
        }
    }
    format!("<path d=\"{path}\"/>")
}

/// A disc, one cut out of it and one laid back in.
fn discs(draws: &mut Draws) -> String {
    let mut disc = |radius: f32, tone: &str| {
        let (x, y) = (draws.within(12., 28.), draws.within(12., 28.));
        format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{radius}\"{tone}/>")
    };
    let (outer, cut, inner) = (
        disc(19., " mask=\"url(#c)\""),
        disc(12.4, ""),
        disc(6.4, ""),
    );
    format!(
        "<mask id=\"c\"><rect width=\"{SIDE}\" height=\"{SIDE}\" fill=\"#fff\"/>{cut}</mask>\
         {outer}{inner}"
    )
}

/// Waves one under another, the whole of them turned.
fn waves(draws: &mut Draws) -> String {
    let (turned, height) = (draws.below(180), 4 + draws.below(5));
    let lines: String = [-10, 0, 10, 20, 30, 40, 50]
        .iter()
        .map(|y| format!("M-20 {y}q10-{height} 20 0t20 0t20 0t20 0"))
        .collect();
    format!(
        "<path d=\"{lines}\" transform=\"rotate({turned} 20 20)\" fill=\"none\" \
         stroke=\"#000\" stroke-width=\"4\"/>"
    )
}

/// A hill and the sun on its open side.
fn hill(draws: &mut Draws) -> String {
    let (left, lean) = (draws.below(2) == 0, draws.within(0., 6.));
    let (top, sun) = match left {
        true => (10. + lean, 31. - lean / 2.),
        false => (30. - lean, 9. + lean / 2.),
    };
    let (rise, size) = (draws.within(9., 14.), draws.within(4., 6.));
    format!(
        "<path d=\"M0 40L{top:.1} 8L40 40z\"/>\
         <circle cx=\"{sun:.1}\" cy=\"{rise:.1}\" r=\"{size:.1}\"/>"
    )
}

/// Numbers drawn from a name, always the same ones: its FNV-1a hash stepped by SplitMix64.
struct Draws(u64);

impl Draws {
    fn of(name: &str) -> Self {
        Self(name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        }))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ mixed >> 31
    }

    fn below(&mut self, end: u64) -> u64 {
        self.next() % end
    }

    fn within(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.below(1000) as f32 / 1000.
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_name_draws_the_same_pattern_every_time() {
        assert_eq!(pattern("eddy", 0.5), pattern(" eddy ", 0.5));
        assert_ne!(pattern("eddy", 0.5), pattern("teddy", 0.5));
    }

    // Kept as drawn: another pattern for the same name would give everyone a new face.
    #[test]
    fn a_face_someone_knows_does_not_change() {
        let eddy = pattern("eddy", 0.5);
        assert_eq!((eddy.ink, eddy.ground), (hex(0x3e9b4f), hex(0xd6efd9)));
        assert!(eddy.shapes.contains("<mask"), "{}", eddy.shapes);
        assert_eq!(ink(" eddy "), eddy.ink);
    }

    #[test]
    fn a_hundred_people_wear_a_hundred_faces() {
        let faces: BTreeSet<String> = (0..100)
            .map(|at| {
                let Pattern { ink, shapes, .. } = pattern(&format!("person {at}"), 0.5);
                format!("{ink:?}{shapes}")
            })
            .collect();
        assert_eq!(faces.len(), 100);
    }

    #[test]
    fn a_square_face_is_cut_to_its_own_corners() {
        assert!(pattern("eddy", 0.).shapes.contains("rx=\"0.00\""));
        assert!(pattern("eddy", 0.5).shapes.contains("rx=\"20.00\""));
    }
}
