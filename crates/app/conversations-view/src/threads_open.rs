//! A thread open below its message: its replies stand as tall as they are, at most seven tenths of
//! the conversation's pane, until the reader drags its edge; each conversation's roots apart. A
//! composer stands at most the three tenths left, its text and staged files scrolling inside.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::state::Pointed;
use crate::{Conversation, Pane};

const OPENS_AT_MOST_OF_THE_PANE: f32 = 0.7;

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct ThreadsOpening {
    dragged_to: BTreeMap<String, BTreeMap<u64, f32>>,
    #[serde(skip)]
    drawn_at: BTreeMap<String, BTreeMap<u64, f32>>,
}

impl ThreadsOpening {
    pub(crate) fn tallest(&self, room: &str, root: u64) -> Tallest {
        match at(&self.dragged_to, room, root) {
            Some(dragged) => Tallest::Dragged(dragged),
            None => Tallest::MostOfThePane,
        }
    }

    pub(crate) fn drawn(&mut self, room: &str, root: u64, height: f32, replies_settled: bool) {
        (self.drawn_at.entry(room.to_owned()).or_default()).insert(root, height);
        let dragged = (self.dragged_to.get_mut(room)).and_then(|roots| roots.get_mut(&root));
        if let Some(dragged) = dragged.filter(|_| replies_settled) {
            *dragged = dragged.min(height);
        }
    }

    pub(crate) fn drag(&mut self, room: &str, root: u64, dy: f32, pane: f32) {
        let from = match at(&self.dragged_to, room, root) {
            Some(dragged) => dragged,
            None => {
                at(&self.drawn_at, room, root).unwrap_or(Tallest::MostOfThePane.of(px(pane)).into())
            }
        };
        let to = (from + dy).clamp(0., pane.max(0.));
        (self.dragged_to.entry(room.to_owned()).or_default()).insert(root, to);
    }
}

fn at(heights: &BTreeMap<String, BTreeMap<u64, f32>>, room: &str, root: u64) -> Option<f32> {
    heights.get(room)?.get(&root).copied()
}

/// How tall a thread's replies stand at most: what the reader dragged, else a share of the pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tallest {
    Dragged(f32),
    MostOfThePane,
}

impl Tallest {
    pub(crate) fn of(self, pane: Pixels) -> Pixels {
        match self {
            Tallest::Dragged(height) => px(height),
            Tallest::MostOfThePane => pane * OPENS_AT_MOST_OF_THE_PANE,
        }
    }
}

pub(crate) fn capped(list: view::List, cap: Option<Tallest>) -> AnyElement {
    match cap {
        Some(cap) => {
            fitted(list, move |size, style| style.max_h(cap.of(size.height))).into_any_element()
        }
        None => list.into_any_element(),
    }
}

pub(crate) fn composer_tallest(pane: Pixels) -> Pixels {
    pane * (1. - OPENS_AT_MOST_OF_THE_PANE)
}

pub(crate) struct Shade {
    pub(crate) rest: view::Hsla,
    pub(crate) hover: view::Hsla,
}

pub(crate) fn shade(threaded: bool, theme: &Theme) -> Shade {
    Shade {
        rest: match threaded {
            true => theme.surface,
            false => theme.background,
        },
        hover: theme.surface_raised,
    }
}

impl Conversation {
    pub(crate) fn flat(&self) -> bool {
        (self.room.as_ref()).is_some_and(|room| !crate::place::threads(&room.id))
    }

    pub(crate) fn list_fit(&self, pane: Pane) -> ListFit {
        let in_its_frame = match self.frame_layout {
            view::methods::FrameLayout::Flow => return ListFit::Whole,
            view::methods::FrameLayout::Fit => ListFit::Shrinks,
            view::methods::FrameLayout::Fill => ListFit::Fill,
        };
        let Pane::Thread(root) = pane else {
            return in_its_frame;
        };
        let Some(room) = (self.room.as_ref()).filter(|_| self.boxed_below_its_message(root)) else {
            return in_its_frame;
        };
        ListFit::Capped(self.threads_open.tallest(&room.id, root))
    }

    pub(crate) fn laid_out_whole(&self, pane: Pane) -> bool {
        let in_the_timelines_flow = pane
            .root()
            .is_some_and(|root| self.alone() != Some(root) && !self.boxed_below_its_message(root));
        in_the_timelines_flow || matches!(self.list_fit(pane), ListFit::Whole)
    }

    pub(crate) fn boxed_below_its_message(&self, root: u64) -> bool {
        !self.flat() && self.alone() != Some(root)
    }

    pub(crate) fn threaded(&self, pane: Pane, seq: u64) -> bool {
        match pane {
            Pane::Thread(_) => true,
            Pane::Timeline => {
                (self.room.as_ref()).is_some_and(|room| room.threads.contains_key(&seq))
            }
        }
    }

    pub(crate) fn on_thread_shade(&self, pane: Pane) -> bool {
        (pane.root()).is_some_and(|root| self.boxed_below_its_message(root))
    }

    pub(crate) fn holds_a_thread_below(&self, pane: Pane, seq: u64) -> bool {
        let opened = pane == Pane::Timeline && self.threaded(pane, seq);
        opened && self.boxed_below_its_message(seq)
    }

    pub(crate) fn strip_shows(&self, pane: Pane, seq: u64) -> StripShows {
        let threaded_root = pane == Pane::Timeline && self.threaded(pane, seq);
        match self.pointed((pane, seq)) {
            Pointed::Clicked if !threaded_root => StripShows::Always,
            Pointed::Rest | Pointed::Tapped | Pointed::Clicked => StripShows::UnderPointer,
        }
    }
}

/// When a message's action strip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripShows {
    /// Always: a chosen message's.
    Always,
    /// While the pointer is on its row or on the strip, as the host draws it.
    UnderPointer,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tallest(opening: &ThreadsOpening, room: &str, root: u64) -> f32 {
        opening.tallest(room, root).of(px(1000.)).into()
    }

    #[test]
    fn a_thread_opens_at_most_seven_tenths_of_the_pane() {
        let opening = ThreadsOpening::default();
        assert_eq!(tallest(&opening, "a", 1), 700.);
    }

    #[test]
    fn a_first_drag_starts_from_the_height_drawn_not_the_cap() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 200., true);
        opening.drag("a", 1, -50., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 150.);
        opening.drag("a", 1, -30., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 120.);
    }

    #[test]
    fn a_drag_keeps_the_box_between_nothing_and_the_whole_pane() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 600., true);
        opening.drag("a", 1, 900., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 1000.);
        opening.drag("a", 1, -5000., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 0.);
    }

    #[test]
    fn a_height_dragged_past_the_replies_settles_on_them_once_they_are_read() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 300., true);
        opening.drag("a", 1, 400., 1000.);
        opening.drawn("a", 1, 80., false);
        assert_eq!(tallest(&opening, "a", 1), 700.);
        opening.drawn("a", 1, 320., true);
        assert_eq!(tallest(&opening, "a", 1), 320.);
        opening.drag("a", 1, -20., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 300.);
    }

    #[test]
    fn each_thread_and_each_rooms_root_keeps_its_own_height() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 700., true);
        opening.drag("a", 1, -100., 1000.);
        assert_eq!(tallest(&opening, "a", 1), 600.);
        assert_eq!(tallest(&opening, "a", 2), 700.);
        assert_eq!(tallest(&opening, "b", 1), 700.);
    }
}

/// How tall a pane's list stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ListFit {
    /// It fills the box it is drawn in and scrolls inside it.
    Fill,
    /// It is as tall as its rows up to the cap, and scrolls past it.
    Capped(Tallest),
    /// It is as tall as all its rows, and the page its frame flows in scrolls it.
    Whole,
    /// It is as tall as its rows until the frame that fits it is full, then shrinks and scrolls inside it.
    Shrinks,
}

impl ListFit {
    pub(crate) fn fits(self) -> bool {
        self != ListFit::Fill
    }

    pub(crate) fn cap(self) -> Option<Tallest> {
        match self {
            ListFit::Capped(cap) => Some(cap),
            ListFit::Fill | ListFit::Whole | ListFit::Shrinks => None,
        }
    }
}
