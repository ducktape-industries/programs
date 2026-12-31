//! What another account just wrote, told once where it stands as it lands: a light behind it and a tag
//! with the name of whoever wrote it. Both are seen, clear and rest.
use gpui::StyleRefinement;

use super::{Ladder, a_step_a_shade, clears_from, space};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, FontWeight, Stateful};

const LIGHT: f32 = 0.2;

const CLEARS: Timing = Timing {
    duration_ms: 1950,
    delay_ms: 650,
    curve: a_step_a_shade(LIGHT),
};

/// The light, over all of the `relative` element it is put in and under what comes after it there. Its
/// `id` names the change, so that the next one lights anew.
pub fn written_light(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    let tone = theme.highlight;
    let lit = StyleRefinement::default().bg(tone.opacity(LIGHT));
    div()
        .id(id)
        .absolute()
        .inset_0()
        .bg(tone.opacity(0.))
        .motion(clears_from(lit, CLEARS))
}

/// Who wrote it, in the colour of the light, after a face where there is room for one.
pub fn written_by(
    id: impl Into<ElementId>,
    name: String,
    face: Option<Div>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let seen = StyleRefinement::default().opacity(1.);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::XS)
        .py(space::HAIR)
        .bg(theme.highlight)
        .text_type(ladder.secondary)
        .text_color(theme.background)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .opacity(0.)
        .motion(clears_from(seen, CLEARS))
        .children(face)
        .child(name)
}
