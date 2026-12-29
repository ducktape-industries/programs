//! What stands where a read has not landed: what is read, as a screen reader hears it, and the shape
//! of what it brings.
use view::design::{Ladder, Type, placeholder};
use view::prelude::*;
use view::{Div, Pixels, Stateful};

use crate::id;
use crate::words::COMPARING;

const STANDING_W: Pixels = px(88.);

pub(crate) const NEW_CHANGE: &str = "new-change";

type Shape = for<'a> fn(design::Coming<'a>) -> design::Coming<'a>;

#[derive(Clone, Copy)]
pub(crate) struct Reading {
    pub(crate) said: Words,
    shape: Shape,
}

pub(crate) fn standing(named: &str, role: Type, theme: &Theme) -> Stateful<Div> {
    let line = placeholder::line(role, STANDING_W, theme.surface_raised);
    let line = placeholder::region(id(format!("forge-ref-comparing-{named}")), COMPARING, line);
    line.flex_none().w(STANDING_W)
}

impl Reading {
    pub(crate) const fn of(said: Words, shape: Shape) -> Self {
        Reading { said, shape }
    }

    pub(crate) fn drawn(
        &self,
        id: impl Into<ElementId>,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Stateful<Div> {
        (self.shape)(design::coming(id, self.said, ladder, theme)).build()
    }
}
