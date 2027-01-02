//! The panes side by side: the task list, the task opened or being made, and its details beside it. How
//! each stands at a size is worked out here alone.
use view::design::{self, Held, SidePane};
use view::prelude::*;

use crate::{Opening, Tasks};

const SIDE: f32 = design::width::SIDE as f32;
const TASK: f32 = design::width::DETAIL as f32;
const LINE: f32 = 1.;
const LIST_SHARE: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Panes {
    pub(crate) list: SidePane,
    pub(crate) details: SidePane,
    opened: Option<Opening>,
}

impl Default for Panes {
    fn default() -> Self {
        Self::wanting(0., 0., None)
    }
}

impl Panes {
    pub(crate) fn of(view: &Tasks) -> Self {
        let opened = match view.drafted() {
            Some(_) => Some(Opening::Browsing),
            None => view.opened.map(|_| view.opening),
        };
        Self::wanting(view.list_w, view.details_w, opened)
    }

    fn wanting(list_w: f32, details_w: f32, opened: Option<Opening>) -> Self {
        let list = SidePane::before(SIDE, TASK);
        let details = SidePane::after(SIDE, TASK - LINE);
        Self {
            list: match list_w > 0. {
                true => list.wants(list_w),
                false => list.wants_share(LIST_SHARE),
            },
            details: match details_w > 0. {
                true => details.wants(details_w),
                false => details,
            },
            opened,
        }
    }

    pub(crate) fn has_a_task(self) -> bool {
        self.opened.is_some()
    }

    /// Whether the list may be on the screen at all: a task a link opened stands in its place at any width.
    pub(crate) fn have_a_list(self) -> bool {
        self.opened != Some(Opening::Linked)
    }

    pub(crate) fn beside(self, width: Pixels) -> bool {
        self.have_a_list() && self.list.docks(width)
    }

    pub(crate) fn single_column(self, width: Pixels) -> bool {
        !self.beside(width) && !self.details_fit(width)
    }

    /// How wide the list is drawn; nothing where the opened task stands in its place.
    pub(crate) fn list_across(self, width: Pixels) -> Option<f32> {
        match (self.beside(width), self.has_a_task()) {
            (_, false) => Some(width.into()),
            (true, true) => Some(self.list.width(width)),
            (false, true) => None,
        }
    }

    fn task_across(self, width: Pixels) -> Pixels {
        match self.beside(width) {
            true => width - px(self.list.width(width) + LINE),
            false => width,
        }
    }

    fn details_fit(self, width: Pixels) -> bool {
        self.details.docks(self.task_across(width))
    }

    pub(crate) fn details_held(self, size: Size<Pixels>) -> Held {
        self.details.held(Size {
            width: self.task_across(size.width),
            ..size
        })
    }
}

/// Where the opened task's details stand: folded, docked beside its flow, or in the flow's place where
/// both do not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Details {
    Folded,
    Docked,
    InPlace,
}

impl Tasks {
    pub(crate) fn draws_the_list(&self, cx: &App) -> bool {
        let panes = Panes::of(self);
        cx.measure(move |size| panes.list_across(size.width).is_some())
    }

    pub(crate) fn details_stand(&self, cx: &App) -> Details {
        let panes = Panes::of(self);
        let fit = cx.measure(move |size| panes.details_fit(size.width));
        match (self.details, fit) {
            (false, _) => Details::Folded,
            (true, true) => Details::Docked,
            (true, false) => Details::InPlace,
        }
    }

    pub(crate) fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details = !self.details;
        cx.notify();
    }

    pub(crate) fn leave_details_in_place(&mut self, cx: &mut Context<Self>) {
        if self.details_stand(cx) == Details::InPlace {
            self.details = false;
            cx.notify();
        }
    }
}
