//! Sizes shared by the account forms.
use view::prelude::*;
pub(crate) const WORDS: view::Rems = design::rem(120.);

pub(crate) fn side(most: f32, cx: &App) -> f32 {
    let margins = f32::from(design::space::BLOCK.to_pixels(cx.rem_size())) * 2.;
    cx.measure(move |pane| (f32::from(pane.width) - margins).min(most).max(0.))
}
