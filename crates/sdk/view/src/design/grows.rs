//! What opens from where it was pressed: its ground grows out of one corner of the place it takes,
//! and what stands on it comes in turn, each at its own size. It leaves by fading.
use super::{COMES_OUT, DRAWN_OUT, Ladder, SHUTS, faded};
use crate::motion::{Enter, Exit, Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Stateful};
use gpui::{Anchor, Bounds, Pixels, Point, Size, StyleRefinement, point, px, relative};

const SHUT: f32 = 0.98;

/// Between a button and the menu it drops.
const APART: Pixels = px(4.);

const ROW_WAITS_MS: u32 = 90;

const ROW_AFTER_ROW_MS: u32 = 30;

/// Where a menu opens: at the point that was pressed, or beside the button that drops it, under it or,
/// where there is more room, over it, with one edge of both in line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAt {
    Point(Point<Pixels>),
    Beside(Bounds<Pixels>),
}

/// A menu opened either by a button or as a row's context menu, before and after measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuOrigin {
    Button,
    Row,
    Placed(MenuAt),
}

impl MenuOrigin {
    pub fn context(point: Point<Pixels>) -> Self {
        Self::Placed(MenuAt::Point(point))
    }

    pub fn place(&mut self, bounds: Bounds<Pixels>) -> bool {
        *self = match self {
            Self::Button => Self::Placed(MenuAt::Beside(bounds)),
            Self::Row => Self::context(bounds.bottom_left()),
            Self::Placed(_) => return false,
        };
        true
    }
}

impl From<Point<Pixels>> for MenuAt {
    fn from(at: Point<Pixels>) -> Self {
        Self::Point(at)
    }
}

impl From<Bounds<Pixels>> for MenuAt {
    fn from(button: Bounds<Pixels>) -> Self {
        Self::Beside(button)
    }
}

impl MenuAt {
    /// The point a menu of `size` grows from in a pane of `whole`, and which of its corners is there.
    pub(super) fn grows(self, size: Size<Pixels>, whole: Size<Pixels>) -> (Point<Pixels>, Corner) {
        let button = match self {
            Self::Point(at) => return (at, Corner::of(at, size, whole)),
            Self::Beside(button) => button,
        };
        let (over, under) = (button.top() - APART, button.bottom() + APART);
        let back = button.left() + size.width > whole.width;
        let is_too_tall = under + size.height > whole.height;
        let up = is_too_tall & (over > whole.height - under);
        let across = match back {
            true => button.right(),
            false => button.left(),
        };
        let down = match up {
            true => over,
            false => under,
        };
        (point(across, down), Corner::that_goes(back, up))
    }
}

/// Which corner of what opens the press is at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub fn of(at: Point<Pixels>, size: Size<Pixels>, whole: Size<Pixels>) -> Self {
        let back = at.x + size.width > whole.width;
        let up = at.y + size.height > whole.height;
        Self::that_goes(back, up)
    }

    fn that_goes(back: bool, up: bool) -> Self {
        match (back, up) {
            (false, false) => Self::TopLeft,
            (true, false) => Self::TopRight,
            (false, true) => Self::BottomLeft,
            (true, true) => Self::BottomRight,
        }
    }

    pub(super) fn anchor(self) -> Anchor {
        match self {
            Self::TopLeft => Anchor::TopLeft,
            Self::TopRight => Anchor::TopRight,
            Self::BottomLeft => Anchor::BottomLeft,
            Self::BottomRight => Anchor::BottomRight,
        }
    }

    pub fn turn(self, index: usize, count: usize) -> usize {
        match self {
            Self::TopLeft | Self::TopRight => index,
            Self::BottomLeft | Self::BottomRight => count.saturating_sub(index + 1),
        }
    }

    fn shut(self) -> StyleRefinement {
        let mut shut = StyleRefinement::default();
        let far = Some(relative(SHUT).into());
        match self {
            Self::TopLeft | Self::BottomLeft => shut.inset.right = far,
            Self::TopRight | Self::BottomRight => shut.inset.left = far,
        }
        match self {
            Self::TopLeft | Self::TopRight => shut.inset.bottom = far,
            Self::BottomLeft | Self::BottomRight => shut.inset.top = far,
        }
        shut
    }
}

fn whole(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top(relative(0.))
        .right(relative(0.))
        .bottom(relative(0.))
        .left(relative(0.))
}

fn from(shut: StyleRefinement, timing: Timing) -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(shut),
                ..Default::default()
            },
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn grown_ground(corner: Corner) -> Stateful<Div> {
    whole("ground").motion(from(corner.shut(), COMES_OUT))
}

pub fn drawn_out_ground(timing: Timing) -> Stateful<Div> {
    let mut shut = StyleRefinement::default();
    shut.inset.left = Some(relative(SHUT).into());
    whole("ground").motion(from(shut, timing))
}

pub fn drawn_out(field: impl IntoElement, blank: bool, ladder: &Ladder) -> Div {
    let ground = match blank {
        true => drawn_out_ground(DRAWN_OUT),
        false => whole("ground"),
    };
    let ground = ground.overflow_hidden().child(field);
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h(ladder.control)
        .child(ground)
}

pub fn comes_after(turn: usize) -> Motion {
    let mut enter = super::arrives().enter;
    if let Some(enter) = enter.as_mut() {
        enter.timing.delay_ms = ROW_WAITS_MS + ROW_AFTER_ROW_MS * turn as u32;
    }
    Motion {
        enter,
        ..Default::default()
    }
}

pub fn shuts() -> Motion {
    Motion {
        exit: Some(Exit {
            pose: faded(0.),
            timing: SHUTS,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn button(left: f32, top: f32) -> MenuAt {
        Bounds::new(point(px(left), px(top)), size(px(80.), px(28.))).into()
    }

    fn grows(at: MenuAt) -> (f32, f32, Corner) {
        let (menu, pane) = (size(px(200.), px(120.)), size(px(1000.), px(600.)));
        let (at, corner) = at.grows(menu, pane);
        (at.x.into(), at.y.into(), corner)
    }

    #[test]
    fn a_menu_never_covers_the_button_that_drops_it() {
        assert_eq!(grows(button(300., 40.)), (300., 72., Corner::TopLeft));
        assert_eq!(grows(button(910., 40.)), (990., 72., Corner::TopRight));
        assert_eq!(grows(button(300., 560.)), (300., 556., Corner::BottomLeft));
        assert_eq!(grows(button(910., 560.)), (990., 556., Corner::BottomRight));
    }

    #[test]
    fn a_menu_that_fits_neither_way_takes_the_side_with_more_room() {
        let tall = size(px(200.), px(590.));
        let pane = size(px(1000.), px(600.));
        let (_, corner) = button(300., 100.).grows(tall, pane);
        assert_eq!(corner, Corner::TopLeft);
    }

    #[test]
    fn a_menu_asked_for_at_a_point_opens_at_it() {
        let at = point(px(910.), px(560.));
        assert_eq!(grows(at.into()), (910., 560., Corner::BottomRight));
    }
}
