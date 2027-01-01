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
    pub edge: String,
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
    let bends: &[f32] = match glass.dispersion == 0. {
        true => &[0.],
        false => &[-APART, 0., APART],
    };
    let mut ways = vec![Vec::new(); bends.len()];
    let mut edge = Vec::new();
    for down in 0..high {
        for across in 0..wide {
            let at = [
                ((across as f32 + 0.5) / wide as f32 - 0.5) * size[0],
                ((down as f32 + 0.5) / high as f32 - 0.5) * size[1],
            ];
            let (far, out) = outside(at, size, radii);
            let leans = (deep + far).clamp(0., deep) / deep;
            let faces = (1. - leans * leans).max(0.).sqrt();
            let thrown = (1. - faces).powi(5) * (1. - glass.light_intensity);
            edge.extend([255, (thrown.clamp(0., 1.) * 255.).round() as u8]);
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
        let colors = way.iter().flat_map(|[x, y]| [told(*x), told(*y), 0]);
        url(
            &colors.collect::<Vec<_>>(),
            [wide, high],
            png::ColorType::Rgb,
        )
    });
    Some(Lens {
        far,
        bent: bent.collect::<Option<_>>()?,
        edge: url(&edge, [wide, high], png::ColorType::GrayscaleAlpha)?,
    })
}

fn url(colors: &[u8], size: [u32; 2], kind: png::ColorType) -> Option<String> {
    let file = gradient::file(colors, size, kind)?;
    let words = BASE64_STANDARD.encode(file);
    Some(format!("data:image/png;base64,{words}"))
}
