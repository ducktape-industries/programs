//! Glass as Grida bends light through it, told in pictures a filter of an SVG reads. A pane has the
//! edge of a lens, as wide as the glass is deep: there its surface leans out, so that what lies
//! behind is seen from further in, and some of the light is thrown back. The middle is flat.
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use grida::cg::fe::FeLiquidGlass;
use grida::math2::transform::AffineTransform;

use crate::drawing::gradient;

pub struct Lens {
    /// How far light is bent the one way and the other together, at most.
    pub far: f32,
    /// From how far off each point shows what lies behind: across in red and down in green, half of
    /// each where it is not bent. One for all colours, or one each for red, green and blue.
    pub bent: Vec<String>,
    /// The light the edge throws back.
    pub edge: Option<String>,
}

/// How many points the edge of a lens is told in, across.
const FINE: f32 = 24.;

/// How many points a picture of a lens is wide or high at most.
const MOST: f32 = 512.;

/// How much more or less the glass bends red and blue than green.
const APART: f32 = 0.15;

/// How far a point, told from the middle of a box, is outside it, and which way is out. Each corner
/// has the roundness Grida's shader gives it, which is not its own but at the top right.
fn outside([x, y]: [f32; 2], [wide, high]: [f32; 2], radii: [f32; 4]) -> (f32, [f32; 2]) {
    let [top_left, top_right, bottom_right, bottom_left] = radii;
    let radius = match (x > 0., y > 0.) {
        (true, true) => top_left,
        (true, false) => top_right,
        (false, true) => bottom_right,
        (false, false) => bottom_left,
    };
    let past = [x.abs() - wide / 2. + radius, y.abs() - high / 2. + radius];
    let [across, down] = past.map(|past| past.max(0.));
    let corner = across.hypot(down);
    let far = past[0].max(past[1]).min(0.) + corner - radius;
    let out = match corner > 0. {
        true => [across / corner, down / corner],
        false if past[0] > past[1] => [1., 0.],
        false => [0., 1.],
    };
    (far, [out[0] * x.signum(), out[1] * y.signum()])
}

/// Consecutive rows or columns with the same light at every point along them.
struct Strip {
    at: f32,
    count: usize,
}

fn strips(side: f32, points: u32, radii: [f32; 4], deep: f32) -> Vec<Strip> {
    let at = |i: u32| ((i as f32 + 0.5) / points as f32 - 0.5) * side;
    let straight = |at: f32| {
        let from_edge = at.abs() - side / 2.;
        radii.iter().all(|radius| {
            let past = from_edge + radius;
            past <= 0. && deep + (past - radius) <= 0.
        })
    };
    let positions: Vec<_> = (0..points).map(at).collect();
    let alike = |&a: &f32, &b: &f32| (a > 0.) == (b > 0.) && straight(a) && straight(b);
    positions
        .chunk_by(alike)
        .map(|strip| Strip {
            at: strip[0],
            count: strip.len(),
        })
        .collect()
}

/// The lens at full resolution, with the flat middle and straight edges each sampled by strip.
struct Grid {
    size: [u32; 2],
    columns: Vec<Strip>,
    rows: Vec<Strip>,
}

impl Grid {
    fn url<const N: usize>(
        &self,
        mut pixels: impl Iterator<Item = [u8; N]>,
        kind: png::ColorType,
    ) -> Option<String> {
        let [wide, high] = self.size.map(|n| n as usize);
        let mut colors = Vec::with_capacity(wide * high);
        for row in &self.rows {
            let start = colors.len();
            for column in &self.columns {
                colors.extend(std::iter::repeat_n(pixels.next()?, column.count));
            }
            for _ in 1..row.count {
                colors.extend_from_within(start..start + wide);
            }
        }
        let file = gradient::file(colors.as_flattened(), self.size, kind)?;
        let words = BASE64_STANDARD.encode(file);
        Some(format!("data:image/png;base64,{words}"))
    }
}

/// The glass a box of `size` with round corners is, as it stands when it is turned by `turn`.
pub fn lens(
    glass: &FeLiquidGlass,
    size: [f32; 2],
    radii: [f32; 4],
    turn: &AffineTransform,
) -> Option<Lens> {
    let deep = glass.depth.max(1.);
    let fine = (FINE / deep).clamp(0.25, 2.);
    let [wide, high] = size.map(|side| (side * fine).ceil().clamp(2., MOST) as u32);
    let grid = Grid {
        size: [wide, high],
        columns: strips(size[0], wide, radii, deep),
        rows: strips(size[1], high, radii, deep),
    };
    let bends: &[f32] = match glass.dispersion == 0. {
        true => &[0.],
        false => &[-APART, 0., APART],
    };
    let points = grid.columns.len() * grid.rows.len();
    let mut ways: Vec<_> = bends.iter().map(|_| Vec::with_capacity(points)).collect();
    let mut edge = (glass.light_intensity < 1.).then(|| Vec::with_capacity(points));
    for row in &grid.rows {
        for column in &grid.columns {
            let (far, out) = outside([column.at, row.at], size, radii);
            let leans = (deep + far).clamp(0., deep) / deep;
            let faces = (1. - leans * leans).max(0.).sqrt();
            if let Some(edge) = &mut edge {
                let thrown = (1. - faces).powi(5) * (1. - glass.light_intensity);
                edge.push([255, (thrown.clamp(0., 1.) * 255.).round() as u8]);
            }
            for (way, bend) in ways.iter_mut().zip(bends) {
                let slows = 1. / (1. + glass.refraction + bend * glass.dispersion);
                let goes_on = 1. - slows * slows * (1. - faces * faces);
                let by = (slows * faces - goes_on.max(0.).sqrt()) * leans * deep / 2.;
                way.push(gradient::put(turn, out.map(|out| out * by)));
            }
        }
    }
    let far = ways.iter().flatten().flatten();
    let far = far.fold(0.5, |far: f32, by| far.max(by.abs())) * 2.;
    let bent = ways.iter().map(|way| {
        let told = |by: f32| ((by / far + 0.5) * 255.).round() as u8;
        let colors = way.iter().map(|[x, y]| [told(*x), told(*y), 0]);
        grid.url(colors, png::ColorType::Rgb)
    });
    Some(Lens {
        far,
        bent: bent.collect::<Option<_>>()?,
        edge: match edge {
            Some(edge) => Some(grid.url(edge.into_iter(), png::ColorType::GrayscaleAlpha)?),
            None => None,
        },
    })
}
