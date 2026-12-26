//! What opens from where it was pressed: its ground grows out of one corner of the place it takes,
//! and what stands on it comes in turn, each at its own size. It leaves by fading.
use super::{COMES_OUT, DRAWN_OUT, Ladder, SHUTS, faded};
use crate::motion::{Enter, Exit, Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Stateful};
use gpui::{StyleRefinement, relative};

const SHUT: f32 = 0.98;

const ROW_WAITS_MS: u32 = 90;

const ROW_AFTER_ROW_MS: u32 = 30;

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
    pub fn of(
        at: gpui::Point<gpui::Pixels>,
        size: gpui::Size<gpui::Pixels>,
        whole: gpui::Size<gpui::Pixels>,
    ) -> Self {
        let back = at.x + size.width > whole.width;
        let up = at.y + size.height > whole.height;
        match (back, up) {
            (false, false) => Self::TopLeft,
            (true, false) => Self::TopRight,
            (false, true) => Self::BottomLeft,
            (true, true) => Self::BottomRight,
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
