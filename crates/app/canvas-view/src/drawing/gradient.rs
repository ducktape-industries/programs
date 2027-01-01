//! A gradient as a picture its box stretches, or as the colour of any one point of its box. gpui
//! fills a box along a line between two colours; Grida's have any number of them, along a line, out
//! from a middle or round it.
use std::f32::consts::TAU;
use std::sync::Arc;

use grida::cg::CGColor;
use grida::cg::types::{GradientStop, Paint};
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use grida_editor::paint_session::gradient::ops::color_at;
use view::{Image, ImageFormat};

/// How many points the picture of a box is wide and high. Between them the screen mixes the colours
/// itself.
pub const SIDE: u16 = 64;

/// The same for a gradient that turns from one colour to another at once.
pub const FINE: u16 = 256;

/// Whether gpui fills a box with `paint` by itself: two colours, from one side to the one across.
pub fn is_plain(paint: &Paint) -> bool {
    let Paint::LinearGradient(paint) = paint else {
        return false;
    };
    let from = put(&paint.transform, [paint.xy1.x(), paint.xy1.y()]);
    let to = put(&paint.transform, [paint.xy2.x(), paint.xy2.y()]);
    let is_upright = { from.iter().zip(to) }.any(|(from, to)| (to - from).abs() < 1e-4);
    paint.stops.len() == 2 && is_upright
}

/// How many points show `paint` as it is.
pub fn side(paint: &Paint) -> u16 {
    let stops = match paint {
        Paint::LinearGradient(paint) => &paint.stops,
        Paint::RadialGradient(paint) => &paint.stops,
        Paint::DiamondGradient(paint) => &paint.stops,
        Paint::SweepGradient(paint) => {
            let ends = paint.stops.first().zip(paint.stops.last());
            let has_a_seam = ends.is_some_and(|(first, last)| first.color != last.color);
            if has_a_seam {
                return FINE;
            }
            &paint.stops
        }
        _ => return SIDE,
    };
    let is_sharp = |[from, to]: &[GradientStop; 2]| {
        from.color != to.color && (to.offset - from.offset) * f32::from(SIDE) < 4.
    };
    match stops.array_windows().any(is_sharp) {
        true => FINE,
        false => SIDE,
    }
}

/// The colour `paint` has at each point of its box, which is one wide and one high.
fn hues(paint: &Paint) -> Option<impl Fn([f32; 2]) -> CGColor> {
    let (transform, stops, opacity) = match paint {
        Paint::LinearGradient(paint) => (&paint.transform, &paint.stops, paint.opacity),
        Paint::RadialGradient(paint) => (&paint.transform, &paint.stops, paint.opacity),
        Paint::SweepGradient(paint) => (&paint.transform, &paint.stops, paint.opacity),
        Paint::DiamondGradient(paint) => (&paint.transform, &paint.stops, paint.opacity),
        _ => return None,
    };
    let from_box = transform.inverse()?;
    Some(move |at| {
        let color = color_at(stops, along(paint, put(&from_box, at)));
        let seen = (f32::from(color.a) * opacity).round() as u8;
        CGColor { a: seen, ..color }
    })
}

/// The part `shown` of what `paint` looks like over the box `area`, in `side` points each way.
pub fn picture(paint: &Paint, area: Rectangle, shown: Rectangle, side: u16) -> Option<Arc<Image>> {
    let hue = hues(paint)?;
    let middle = |step: u16| (f32::from(step) + 0.5) / f32::from(side);
    let mut colors = Vec::with_capacity(usize::from(side) * usize::from(side) * 4);
    for down in 0..side {
        for across in 0..side {
            let at = [
                (shown.x - area.x + shown.width * middle(across)) / area.width,
                (shown.y - area.y + shown.height * middle(down)) / area.height,
            ];
            let color = hue(at);
            colors.extend([color.r, color.g, color.b, color.a]);
        }
    }
    let file = file(&colors, [side.into(); 2], png::ColorType::Rgba)?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, file)))
}

/// A picture of `colors`, a row after the other, as a file.
pub fn file(colors: &[u8], [wide, high]: [u32; 2], kind: png::ColorType) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, wide, high);
    encoder.set_color(kind);
    encoder.set_compression(png::Compression::Fastest);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(colors).ok()?;
    writer.finish().ok()?;
    Some(file)
}

/// How far along its colours a gradient is at a point of its own space, where the box it fills is
/// one wide and one high.
fn along(paint: &Paint, [x, y]: [f32; 2]) -> f32 {
    let [right, down] = [x - 0.5, y - 0.5];
    match paint {
        Paint::LinearGradient(paint) => {
            let unit = |edge: f32| (edge + 1.) / 2.;
            let from = [unit(paint.xy1.x()), unit(paint.xy1.y())];
            let way = [unit(paint.xy2.x()) - from[0], unit(paint.xy2.y()) - from[1]];
            let far = (x - from[0]) * way[0] + (y - from[1]) * way[1];
            far / (way[0].powi(2) + way[1].powi(2)).max(f32::MIN_POSITIVE)
        }
        Paint::SweepGradient(_) => down.atan2(right).rem_euclid(TAU) / TAU,
        Paint::DiamondGradient(_) => (right.abs() + down.abs()) * 2.,
        _ => right.hypot(down) * 2.,
    }
}

pub fn put(transform: &AffineTransform, [x, y]: [f32; 2]) -> [f32; 2] {
    let [[a, c, e], [b, d, f]] = transform.matrix;
    [a * x + c * y + e, b * x + d * y + f]
}

#[cfg(test)]
mod tests {
    use super::*;
    use grida::cg::prelude::{LinearGradientPaint, RadialGradientPaint};

    fn stops() -> Vec<GradientStop> {
        let stop = |offset, color: CGColor| GradientStop {
            offset,
            color: color.into(),
        };
        vec![
            stop(0., CGColor::RED),
            stop(0.5, CGColor::GREEN),
            stop(1., CGColor::BLUE),
        ]
    }

    /// The colours of the points of a picture, by how far across and how far down each is.
    fn points(paint: &Paint, shown: Rectangle) -> impl Fn(usize, usize) -> [u8; 4] {
        let area = Rectangle {
            x: 0.,
            y: 0.,
            width: 200.,
            height: 100.,
        };
        let picture = picture(paint, area, shown, SIDE).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(picture.bytes().to_vec()))
            .read_info()
            .unwrap();
        let mut points = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut points).unwrap();
        move |across, down| {
            let at = (down * usize::from(SIDE) + across) * 4;
            points[at..at + 4].try_into().unwrap()
        }
    }

    const WHOLE: Rectangle = Rectangle {
        x: 0.,
        y: 0.,
        width: 200.,
        height: 100.,
    };

    #[test]
    fn every_colour_of_a_gradient_is_in_its_picture() {
        let paint = Paint::LinearGradient(LinearGradientPaint {
            stops: stops(),
            ..Default::default()
        });
        let at = points(&paint, WHOLE);
        let edges = [at(0, 9), at(32, 9), at(63, 9)];
        assert!(edges[0][0] > 240 && edges[1][1] > 240 && edges[2][2] > 240);
        assert_eq!(at(32, 0), at(32, 63));

        let half = Rectangle { x: 100., ..WHOLE };
        let half = Rectangle {
            width: 100.,
            ..half
        };
        let at = points(&paint, half);
        assert!(at(0, 9)[1] > 240 && at(63, 9)[2] > 240);
    }

    #[test]
    fn a_round_gradient_begins_in_the_middle() {
        let paint = Paint::RadialGradient(RadialGradientPaint {
            stops: stops(),
            opacity: 0.5,
            ..Default::default()
        });
        let at = points(&paint, WHOLE);
        assert!(at(32, 32)[0] > 240 && at(0, 0)[2] == 255);
        assert_eq!(at(32, 32)[3], 128);
    }
}
