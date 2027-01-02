//! How much a change adds and removes, over its files and in each: as the diff lands the numbers count
//! up once and the two shares grow, one file after another, and a file reached by scrolling stands
//! still.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use view::design::{COUNT, Stood, Type};
use view::prelude::*;
use view::{Div, Stateful, StyleRefinement, relative};

use crate::id;

const BETWEEN_FILES_MS: u32 = 90;
const FILES_THAT_COUNT: usize = 10;
const SHARE_H: f32 = 6.;

/// Whether the numbers of a list of files still count: from the render that first draws the list
/// until it is scrolled.
#[derive(Default)]
pub(crate) struct Counting {
    stood: RefCell<Stood>,
    scrolled: Rc<Cell<bool>>,
}

impl Counting {
    pub(crate) fn drawn(&self, cx: &App) -> Rc<Cell<bool>> {
        if !self.stood.borrow_mut().until(cx) {
            self.scrolled.set(false);
        }
        self.scrolled.clone()
    }
}

pub(crate) fn turn(index: usize, scrolled: bool) -> Option<u32> {
    let counts = index < FILES_THAT_COUNT && !scrolled;
    counts.then_some(BETWEEN_FILES_MS * index as u32)
}

fn number(
    at: &str,
    sign: char,
    count: u64,
    role: Type,
    turn: Option<u32>,
    tone: Hsla,
) -> Stateful<Div> {
    let value = format!("{sign}{count}");
    let at = id(at.to_owned());
    let number = match turn {
        Some(delay_ms) => design::rolling_up(at, value, role, delay_ms),
        None => design::rolling(at, value, role),
    };
    number.text_color(tone)
}

pub(crate) fn delta(
    at: &str,
    (added, deleted): (u64, u64),
    role: Type,
    turn: Option<u32>,
    theme: &Theme,
) -> Div {
    let (more, less) = (format!("{at}-added"), format!("{at}-removed"));
    let added = (added > 0).then(|| number(&more, '+', added, role, turn, theme.success));
    let deleted = (deleted > 0).then(|| number(&less, '−', deleted, role, turn, theme.danger));
    div()
        .flex()
        .flex_none()
        .gap(design::space::XS)
        .font_family(design::fonts::FAMILY_MONO)
        .children(added)
        .children(deleted)
}

pub(crate) fn share(at: &str, (added, deleted): (u64, u64), theme: &Theme) -> Stateful<Div> {
    let every = (added + deleted).max(1) as f32;
    let part = |named: &str, count: u64, tone: Hsla| {
        let nothing = StyleRefinement::default().w(relative(0.));
        div()
            .id(id(format!("{at}-{named}")))
            .flex_none()
            .h_full()
            .w(relative(count as f32 / every))
            .bg(tone)
            .motion(design::clears_from(nothing, COUNT))
    };
    div()
        .id(id(at.to_owned()))
        .flex_1()
        .min_w(px(0.))
        .h(px(SHARE_H))
        .rounded_full()
        .overflow_hidden()
        .flex()
        .bg(theme.surface_raised)
        .child(part("added", added, theme.success))
        .child(part("removed", deleted, theme.danger))
}
