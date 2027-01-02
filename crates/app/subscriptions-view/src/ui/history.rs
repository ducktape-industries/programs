//! The trailing list follows the space below the fitted Tasks frame until someone scrolls or
//! the work or requests change. A resize looks again. A press decides for good.
use super::{Look, Now};
use view::design::{rem, space};
use view::prelude::*;
use view::{Bounds, Pixels, Sensor};

#[derive(Default)]
pub(crate) struct HistoryRoom {
    open: bool,
    resize: u64,
    opening: Option<Opening>,
}

struct Opening {
    top: Pixels,
    who: Option<Vec<(u64, usize)>>,
}

impl HistoryRoom {
    pub(crate) fn keep_fold(&mut self) {
        self.opening = None;
    }

    pub(super) fn while_at_work(&mut self, who: Option<&[(u64, usize)]>) {
        let moved = self
            .opening
            .as_ref()
            .is_some_and(|then| then.who.as_deref() != who);
        if moved {
            self.keep_fold();
        }
    }
}

impl Now {
    pub(super) fn shows_history(&self) -> bool {
        match self.history_pressed {
            true => self.history_open,
            false => self.slim() || self.history_room.open,
        }
    }

    fn follows_room(&self) -> bool {
        let signed_in = self.reader.as_ref().is_some_and(|(_, who)| who.is_some());
        let ready = self.has_stood && (!signed_in || self.waits.has_answer());
        ready && !self.slim() && !self.history_pressed && self.visits.nowhere().is_none()
    }

    pub(super) fn history_pane(&self, cx: &Context<Self>) -> Option<Sensor> {
        if !self.follows_room() {
            return None;
        }
        let resized = cx.listener(|view: &mut Now, pane: &Bounds<Pixels>, _, cx| {
            if !view.follows_room() {
                return;
            }
            let who = view.working_above_panel();
            view.history_room.resize += 1;
            view.history_room.opening = Some(Opening {
                top: pane.origin.y,
                who,
            });
            cx.notify();
        });
        Some(design::lies("now-history-pane").on_bounds(resized))
    }

    fn measures_here(&mut self, resize: u64, top: Pixels, cx: &mut Context<Self>) -> bool {
        let fresh = self.history_room.resize == resize && self.follows_room();
        if !fresh {
            return false;
        }
        let Some(opening) = &self.history_room.opening else {
            return false;
        };
        if top != opening.top {
            self.history_room.keep_fold();
            cx.notify();
            return false;
        }
        true
    }

    pub(super) fn scroll_of_history(&self, cx: &Context<Self>) -> Option<Sensor> {
        let watching =
            self.history_room.open && self.history_room.opening.is_some() && self.follows_room();
        if !watching {
            return None;
        }
        let resize = self.history_room.resize;
        let scrolled = cx.listener(move |view: &mut Now, lines: &Bounds<Pixels>, _, cx| {
            view.measures_here(resize, lines.origin.y, cx);
        });
        Some(design::lies(format!("now-lines-at-{resize}")).on_bounds(scrolled))
    }

    pub(super) fn through_heading(&self, look: &Look, cx: &Context<Self>) -> Option<Sensor> {
        let measure = self.history_room.opening.is_some() && self.follows_room();
        if !measure {
            return None;
        }
        let Look {
            measures, ladder, ..
        } = *look;
        let title = if ladder.touch { ladder.header } else { rem(0.) };
        let needed = title + space::XS + measures.three_recent_rows();
        let resize = self.history_room.resize;
        let measured = cx.listener(move |view: &mut Now, above: &Bounds<Pixels>, window, cx| {
            if !view.measures_here(resize, above.origin.y, cx) {
                return;
            }
            let left = window.viewport_size().height - above.size.height;
            let open = left / window.rem_size() >= needed.0;
            if view.history_room.open != open {
                view.history_room.open = open;
                view.came = Default::default();
                cx.notify();
            }
        });
        Some(design::lies(format!("now-through-heading-{resize}")).on_bounds(measured))
    }
}
