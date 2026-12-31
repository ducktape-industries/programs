//! How what somebody else just wrote is drawn: a light under what it says, and their name over it.
use view::design;
use view::prelude::*;
use view::{Div, Stateful, relative};

use super::Look;
use crate::Tables;
use crate::fresh::Lit;

/// How much of what it stands over a name may cover.
pub(super) const NAME_W: f32 = 0.6;

/// The light, to be put before what a `relative` element says.
pub(super) fn light(lit: Option<Lit>, theme: &Theme) -> Option<Stateful<Div>> {
    let id = ElementId::Name(format!("table-lit-{}", lit?.change).into());
    Some(design::written_light(id, theme))
}

/// Who wrote it, to be put after it, at whichever end its words leave free.
pub(super) fn writer(view: &Tables, lit: Option<Lit>, look: Look) -> Option<Div> {
    let lit = lit.filter(|lit| lit.is_named)?;
    let id = ElementId::Name(format!("table-lit-by-{}", lit.change).into());
    let name = design::written_by(id, view.named(lit.by), None, look.ladder, look.theme);
    let end = div().absolute().max_w(relative(NAME_W)).overflow_hidden();
    Some(end.child(name))
}
