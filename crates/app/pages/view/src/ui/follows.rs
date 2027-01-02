//! What of a page follows its reader: a picture at the top gives way as the page is scrolled, a line
//! tells how far down they are, and a finished line sinks to where it goes, out of sight if it must.
use view::design;
use view::motion::{Follows, Motion, Pose, Scroll};
use view::prelude::*;
use view::{Div, Hsla, Pixels, Stateful, StyleRefinement, relative};

const RECEDED: f32 = 0.86;
const RECEDED_FADE: f32 = 0.35;
const READ_LINE: Pixels = px(2.);

fn follows(scroller: &'static str, distance: Option<Pixels>, pose: Pose) -> Motion {
    let scroll = Scroll {
        of: Some(scroller.into()),
        distance: distance.map(f32::from),
        ..Default::default()
    };
    Motion {
        follows: Some(Follows {
            pose,
            scroll: Some(scroll),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(crate) fn recedes(scroller: &'static str, over: Pixels) -> Motion {
    let receded = Pose {
        style: Some(StyleRefinement::default().opacity(RECEDED_FADE)),
        scale: Some(RECEDED),
        ..Default::default()
    };
    follows(scroller, Some(over), receded)
}

pub(crate) fn read_line(id: &'static str, scroller: &'static str, colour: Hsla) -> Stateful<Div> {
    let whole = Pose {
        style: Some(StyleRefinement::default().w(relative(1.))),
        ..Default::default()
    };
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .h(READ_LINE)
        .w(relative(0.))
        .bg(colour)
        .motion(follows(scroller, None, whole))
}

pub(crate) fn sinks_from(above: Pixels) -> Motion {
    let left = Pose {
        translate: Some([0., -f32::from(above)]),
        ..Default::default()
    };
    design::comes_from(left, design::SINK)
}
