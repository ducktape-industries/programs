//! What stands by itself over a screen that is not its own: a few words, a field, some buttons. It
//! brings its ground, an edge and a lift, since nothing says what is under it.
use crate::prelude::*;
use gpui::{BoxShadow, point};

const EDGE_STANDS_OUT: f32 = 0.28;

/// The theme of what is drawn on such a ground, and the ground itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afloat {
    pub theme: Theme,
    over_a_dark_screen: bool,
}

impl Afloat {
    pub fn over(screen: &Theme) -> Self {
        let background = match screen.dark {
            true => screen.surface,
            false => screen.background,
        };
        let edge = screen.faint.opacity(EDGE_STANDS_OUT);
        let theme = Theme {
            background,
            border_strong: screen.border_strong.blend(edge),
            ..*screen
        };
        Self {
            theme,
            over_a_dark_screen: screen.dark,
        }
    }

    /// In the other ink: the reader's own words among others', dark over a light screen and light
    /// over a dark one.
    pub fn in_the_other_ink(screen: &Theme) -> Self {
        let other = match screen.dark {
            true => Theme::light(),
            false => Theme::dark(),
        };
        let theme = Theme {
            background: screen.foreground,
            foreground: screen.background,
            border_strong: screen.foreground,
            ..other
        };
        Self {
            theme,
            over_a_dark_screen: screen.dark,
        }
    }

    pub fn slab<E: Styled>(&self, element: E) -> E {
        element
            .bg(self.theme.background)
            .border_1()
            .border_color(self.theme.border_strong)
            .text_color(self.theme.foreground)
            .shadow(self.lift())
    }

    /// The shadow alone, for a round thing whose ground is its own. It is spent 16 pixels from the
    /// edge, so a frame that keeps that clear round what floats in it cuts none off.
    pub fn lift(&self) -> Vec<BoxShadow> {
        let (far, near) = match self.over_a_dark_screen {
            true => (0.55, 0.4),
            false => (0.18, 0.1),
        };
        vec![cast(4., 5.5, far), cast(1., 2., near)]
    }
}

/// gpui draws `blur` as the deviation of its bell, which is half of what CSS calls a blur.
fn cast(down: f32, blur: f32, depth: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0., 0., 0., depth),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}
