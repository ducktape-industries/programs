//! Now in the sidebar and on its own: the face, one line of words and the place. In very
//! large letters the parts go under each other instead.
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful, relative};

pub const FACE: design::Face = design::Face::of(20.);
pub const HEIGHT: Rems = design::rem(34.);

pub fn each(ladder: &Ladder) -> Rems {
    if ladder.touch { ladder.hit } else { HEIGHT }
}

pub fn row(id: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::sidebar_row(id, false, ladder, theme).map(|row| match ladder.narrow {
        true => row.h_auto().min_h(each(ladder)).flex_wrap(),
        false => row.h(each(ladder)),
    })
}

pub fn parts(face: Div, words: String, place: String, ladder: &Ladder, theme: &Theme) -> [Div; 3] {
    let one = |s: String| match s.contains(['\n', '\r']) {
        true => s.replace(['\n', '\r'], " "),
        false => s,
    };
    let words = design::one_line(design::beside(div()), ladder)
        .text_type(ladder.secondary)
        .child(one(words));
    let place = design::sidebar_caption(one(place), ladder, theme)
        .flex_none()
        .map(|place| match ladder.narrow {
            true => place.max_w_full(),
            false => place.truncate().max_w(relative(1. / 3.)),
        });
    [face, words, place]
}
