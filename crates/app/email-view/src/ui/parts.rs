//! What several pages of Email draw alike.
use view::design::placeholder::Coming;
use view::design::{self, IconButton};
use view::prelude::*;
use view::{Div, Stateful};

use super::Look;
use crate::words;

pub(crate) fn refused(
    id: &str,
    what: &str,
    refusal: &Error,
    look: &Look,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let why = words::unread(what, &design::sentence(refusal));
    design::refused(id, why, &look.ladder, &look.theme, retry)
}

/// What stands where a page is still read, for the caller to say what comes in it.
pub(crate) fn coming<'a>(id: &'static str, look: &'a Look) -> Coming<'a> {
    design::coming(id, words::READING, &look.ladder, &look.theme)
}

pub(crate) fn quiet(said: impl Into<SharedString>, look: &Look) -> Div {
    design::quiet(said, &look.theme)
}

/// A row of a form's or a card's buttons, each on a line of its own under a finger.
pub(crate) fn verb(look: &Look) -> Div {
    let row = div().flex().gap(design::space::XS);
    match look.ladder.touch {
        true => row.flex_col(),
        false => row,
    }
}

/// A card between other things of a page: what it is about, then what it says.
pub(crate) fn framed(
    id: impl Into<ElementId>,
    about: impl Into<SharedString>,
    look: &Look,
) -> Stateful<Div> {
    let about: SharedString = about.into();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(about.clone())
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(look.theme.border)
        .bg(look.theme.surface)
        .child(div().font_weight(design::weight::STRONG).child(about))
}

pub(crate) fn icon_button<F>(
    id: impl Into<ElementId>,
    glyph: &str,
    name: impl Into<SharedString>,
    look: &Look,
    click: F,
) -> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let glyph = design::icon(glyph, look.ladder.icon);
    design::icon_button(id, glyph, name, &look.ladder, &look.theme, click)
}
