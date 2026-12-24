//! A deleted message turns to dust and its place closes behind it. What a neighbour takes over from
//! it opens as the place closes, since whatever came or went at once would move the rows under the
//! dust.
use view::design;
use view::motion::{Exit, Motion, Timing};
use view::prelude::*;
use view::{Div, Stateful};

const WIPE: Timing = design::along(620, 0, [0.3, 0.0, 0.7, 1.0]);
const CLOSES: Timing = design::along(260, 1000, [0.3, 0.0, 0.1, 1.0]);

pub(crate) fn in_its_place(id: impl Into<ElementId>, what: impl IntoElement) -> Stateful<Div> {
    let falls = Motion {
        exit: Some(Exit {
            timing: WIPE,
            dust: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let what = div().id("what").w_full().motion(falls).child(what);
    let place = div().id(id).w_full();
    place.motion(design::stands_as_tall()).child(what)
}

pub(crate) fn its_place(id: impl Into<ElementId>) -> Stateful<Div> {
    let closes = Motion {
        height: Some(CLOSES),
        ..Default::default()
    };
    div().id(id).w_full().motion(closes).child(div().id("gone"))
}

pub(crate) fn opens_behind(id: impl Into<ElementId>, what: impl IntoElement) -> Stateful<Div> {
    let opens = Motion {
        height: Some(CLOSES),
        ..design::fades_from(0., CLOSES)
    };
    div()
        .id(id)
        .w_full()
        .motion(design::joins(opens))
        .child(what)
}
