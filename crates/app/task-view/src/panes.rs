//! The panes side by side: the task list, the task opened or being made, and a task's sessions
//! beside its conversation. How each stands at a size is worked out here alone.
use view::design::{self, Held, SidePane};
use view::prelude::*;

use crate::Tasks;
use crate::river::Axis;

const SIDE: f32 = design::width::SIDE as f32;
const TASK: f32 = design::width::DETAIL as f32;
const LINE: f32 = 1.;
const LIST_SHARE: f32 = 0.35;

/// Where the opened task's sessions are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Out of sight, behind the title row's toggle.
    Folded,
    /// Beside the conversation, which keeps the rest of the pane.
    Docked,
    /// Over the conversation's right edge, which keeps its whole width under them.
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Panes {
    pub(crate) list: SidePane,
    pub(crate) sessions: SidePane,
    /// Whether a task, opened or being made, stands beside the list or in its place.
    opened: bool,
}

impl Default for Panes {
    fn default() -> Self {
        Self::wanting(0., 0., false)
    }
}

impl Panes {
    pub(crate) fn of(view: &Tasks) -> Self {
        let opened = view.opened.is_some() || view.drafted().is_some();
        Self::wanting(view.list_w, view.sessions_w, opened)
    }

    fn wanting(list_w: f32, sessions_w: f32, opened: bool) -> Self {
        let list = SidePane::before(SIDE, TASK);
        let sessions = SidePane::after(SIDE, TASK - LINE);
        Self {
            list: match list_w > 0. {
                true => list.wants(list_w),
                false => list.wants_share(LIST_SHARE),
            },
            sessions: match sessions_w > 0. {
                true => sessions.wants(sessions_w),
                false => sessions,
            },
            opened,
        }
    }

    pub(crate) fn has_a_task(self) -> bool {
        self.opened
    }

    pub(crate) fn beside(self, width: Pixels) -> bool {
        self.list.docks(width)
    }

    /// How wide the list is drawn; nothing where the opened task stands in its place.
    pub(crate) fn list_across(self, width: Pixels) -> Option<f32> {
        match (self.beside(width), self.opened) {
            (_, false) => Some(width.into()),
            (true, true) => Some(self.list.width(width)),
            (false, true) => None,
        }
    }

    pub(crate) fn ticks(self, axis: Axis, width: Pixels) -> Vec<u64> {
        let across = self.list_across(width);
        across.map_or_else(Vec::new, |across| {
            axis.ticks(across, design::width::LABEL as f32)
        })
    }

    fn task_across(self, width: Pixels) -> Pixels {
        match self.beside(width) {
            true => width - px(self.list.width(width) + LINE),
            false => width,
        }
    }

    fn sessions_fit(self, width: Pixels) -> bool {
        self.sessions.docks(self.task_across(width))
    }

    pub(crate) fn sessions_held(self, size: Size<Pixels>) -> Held {
        self.sessions.held(Size {
            width: self.task_across(size.width),
            ..size
        })
    }
}

impl Tasks {
    fn sessions_fit(&self, cx: &App) -> bool {
        let panes = Panes::of(self);
        cx.measure(move |size| panes.sessions_fit(size.width))
    }

    pub(crate) fn draws_the_list(&self, cx: &App) -> bool {
        let panes = Panes::of(self);
        !panes.has_a_task() || cx.measure(move |size| panes.beside(size.width))
    }

    pub(crate) fn placement(&self, cx: &App) -> Placement {
        let fit = self.sessions_fit(cx);
        match (fit, self.sessions_folded, self.sessions_pinned) {
            (true, false, _) => Placement::Docked,
            (false, _, true) => Placement::Over,
            (true, true, _) | (false, _, false) => Placement::Folded,
        }
    }

    pub(crate) fn toggle_sessions(&mut self, cx: &mut Context<Self>) {
        match self.sessions_fit(cx) {
            true => self.sessions_folded = !self.sessions_folded,
            false => self.sessions_pinned = !self.sessions_pinned,
        }
        cx.notify();
    }
}
