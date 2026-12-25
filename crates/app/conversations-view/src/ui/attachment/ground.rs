//! The ground a picture is seen whole on: the picture's own colours, its upper half's at the top and
//! its lower half's at the bottom, deep enough for white words over any picture.
use crate::attach::gallery::Ground;
use view::prelude::*;
use view::wire::gpui::{Background, Rgba, linear_color_stop, linear_gradient};

const TOP: f32 = 0.24;
const BOTTOM: f32 = 0.09;
const MOST_SATURATED: f32 = 0.6;
const SATURATED_PER_SPREAD: f32 = 4.;
const PLAIN: f32 = 0.045;

fn deep([red, green, blue]: [u8; 3], lightness: f32) -> Hsla {
    let part = |byte: u8| f32::from(byte) / 255.;
    let (r, g, b) = (part(red), part(green), part(blue));
    let colour = Hsla::from(Rgba { r, g, b, a: 1. });
    let spread = r.max(g).max(b) - r.min(g).min(b);
    let saturation = (colour.s)
        .min(spread * SATURATED_PER_SPREAD)
        .min(MOST_SATURATED);
    hsla(colour.h, saturation, lightness, 1.)
}

pub(super) fn plain() -> Hsla {
    hsla(0., 0., PLAIN, 1.)
}

pub(super) fn soaked(ground: Ground) -> Option<Background> {
    let (top, bottom) = match ground {
        Ground::Unread => return None,
        Ground::Plain => (plain(), plain()),
        Ground::Tones { upper, lower } => (deep(upper, TOP), deep(lower, BOTTOM)),
    };
    Some(linear_gradient(
        180.,
        linear_color_stop(top, 0.),
        linear_color_stop(bottom, 1.),
    ))
}

pub(super) fn over_it() -> Theme {
    let white = hsla(0., 0., 1., 1.);
    Theme {
        foreground: white,
        muted: white.opacity(0.65),
        faint: white.opacity(0.35),
        surface: white.opacity(0.1),
        surface_raised: white.opacity(0.16),
        accent: white,
        accent_soft: white.opacity(0.22),
        ..Theme::dark()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(colour: Hsla, [red, green, blue]: [i16; 3]) {
        let drawn = Rgba::from(colour);
        for (part, wanted) in [(drawn.r, red), (drawn.g, green), (drawn.b, blue)] {
            let part = (part * 255.).round() as i16;
            assert!((part - wanted).abs() <= 1, "{part} for {wanted}");
        }
    }

    #[test]
    fn a_ground_keeps_its_pictures_hue_and_goes_deep_enough_for_white_words() {
        near(deep([205, 230, 238], TOP), [31, 77, 91]);
        near(deep([244, 150, 90], TOP), [98, 53, 24]);
        near(deep([123, 179, 208], BOTTOM), [12, 26, 34]);
    }

    #[test]
    fn paper_and_ink_hardly_tint_it() {
        near(deep([254, 252, 250], TOP), [65, 61, 57]);
        near(deep([0, 0, 0], BOTTOM), [23, 23, 23]);
    }
}
