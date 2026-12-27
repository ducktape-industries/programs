//! A thread open below its message: its replies stand as tall as they are, at most seven tenths of
//! the conversation's pane, a third of it where a card shows the one message, until the reader drags
//! its edge. Then a drag alone changes how tall they may stand: how tall they were drawn is only
//! where one that shortens them begins. A composer stands at most the three tenths left, its text and
//! staged files scrolling inside.
use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use view::methods::FrameLayout;
use view::prelude::*;

use crate::{Conversation, Pane};

const OPENS_AT_MOST_OF_THE_PANE: f32 = 0.7;
const OPENS_AT_MOST_IN_A_CARD: f32 = 1. / 3.;
const SHORTEST_DRAGGED: f32 = 96.;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct ThreadsOpening {
    chosen: BTreeMap<String, BTreeMap<u64, f32>>,
    #[serde(skip)]
    drawn_at: BTreeMap<String, BTreeMap<u64, Range<f32>>>,
}

impl ThreadsOpening {
    pub(crate) fn tallest(&self, room: &str, root: u64, opens: Tallest) -> Tallest {
        let chosen = at(&self.chosen, room, root);
        chosen.map_or(opens, |chosen| Tallest::Dragged(*chosen))
    }

    pub(crate) fn drawn(&mut self, room: &str, root: u64, top_to_foot: Range<f32>) {
        (self.drawn_at.entry(room.to_owned()).or_default()).insert(root, top_to_foot);
    }

    pub(crate) fn drag(&mut self, (room, root): (&str, u64), dy: f32, opens: Tallest, pane: f32) {
        let tallest = f32::from(self.tallest(room, root, opens).of(px(pane)));
        let drawn = at(&self.drawn_at, room, root)
            .map_or(tallest, |top_to_foot| top_to_foot.end - top_to_foot.start);
        let shortens = dy < 0.;
        let from = match shortens {
            true => tallest.min(drawn),
            false => tallest,
        };
        let to = (from + dy).max(SHORTEST_DRAGGED);
        let leaves_them_as_drawn = shortens && to >= drawn;
        if leaves_them_as_drawn {
            return;
        }
        (self.chosen.entry(room.to_owned()).or_default()).insert(root, to);
    }
}

fn at<'a, T>(
    threads: &'a BTreeMap<String, BTreeMap<u64, T>>,
    room: &str,
    root: u64,
) -> Option<&'a T> {
    threads.get(room)?.get(&root)
}

/// How tall a thread's replies stand at most: what the reader dragged, else a share of the pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tallest {
    Dragged(f32),
    MostOfThePane,
    AThirdOfThePane,
}

impl Tallest {
    pub(crate) fn of(self, pane: Pixels) -> Pixels {
        match self {
            Tallest::Dragged(height) => px(height).min(pane),
            Tallest::MostOfThePane => pane * OPENS_AT_MOST_OF_THE_PANE,
            Tallest::AThirdOfThePane => pane * OPENS_AT_MOST_IN_A_CARD,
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

impl Conversation {
    pub(crate) fn flat(&self) -> bool {
        (self.room.as_ref()).is_some_and(|room| !crate::place::threads(&room.id))
    }

    pub(crate) fn list_fit(&self, pane: Pane) -> ListFit {
        let in_its_frame = match self.laid_out_as() {
            FrameLayout::Flow => ListFit::Whole,
            FrameLayout::Fit => ListFit::Shrinks,
            FrameLayout::Fill => ListFit::Fill,
        };
        let scrolls_in_its_box = (in_its_frame != ListFit::Whole) | self.inline_post().is_some();
        let boxed =
            (pane.root()).filter(|root| scrolls_in_its_box && self.boxed_below_its_message(*root));
        match self.room.as_ref().zip(boxed) {
            Some((room, root)) => {
                let opens = self.threads_open_at_most();
                ListFit::Capped(self.threads_open.tallest(&room.id, root, opens))
            }
            None => in_its_frame,
        }
    }

    pub(crate) fn threads_open_at_most(&self) -> Tallest {
        match self.inline_post() {
            Some(_) => Tallest::AThirdOfThePane,
            None => Tallest::MostOfThePane,
        }
    }

    /// How its frame lays it out. A link's card says so of no view it frames: there one message is as
    /// tall as it is, and a whole conversation stands at its newest in what the card gives it.
    pub(crate) fn laid_out_as(&self) -> FrameLayout {
        let shows_a_message = self.routed.as_ref().is_some_and(|(_, seq)| *seq != 0);
        match (self.frame_layout, self.a_cards_own) {
            (FrameLayout::Fill, true) if shows_a_message => FrameLayout::Flow,
            (FrameLayout::Fill, true) => FrameLayout::Fit,
            (as_given, _) => as_given,
        }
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

    pub(crate) fn box_of(&self, pane: Pane) -> Option<&Range<f32>> {
        let root = pane
            .root()
            .filter(|root| self.boxed_below_its_message(*root))?;
        let room = self.room.as_ref()?;
        at(&self.threads_open.drawn_at, &room.id, root)
    }

    pub(crate) fn threaded(&self, pane: Pane, seq: u64) -> bool {
        match pane {
            Pane::Thread(_) => true,
            Pane::Timeline => (self.room.as_ref()).is_some_and(|room| room.threads.contains(seq)),
        }
    }

    /// The pane is a thread hung below its message, so what it holds are comments on that message.
    pub(crate) fn hangs(&self, pane: Pane) -> bool {
        (pane.root()).is_some_and(|root| self.boxed_below_its_message(root))
    }

    /// When the root was said that a hung thread's first reply stands under.
    pub(crate) fn hangs_under(&self, pane: Pane) -> Option<u64> {
        let root = pane.root().filter(|_| self.hangs(pane))?;
        let thread = self.room.as_ref()?.threads.get(root)?;
        thread.root_row.as_ref().map(|root| root.time)
    }

    /// The messages of the pane whose thread is open below them.
    pub(crate) fn unfolded(&self, pane: Pane) -> Vec<u64> {
        let room = self.room.as_ref().filter(|_| pane == Pane::Timeline);
        room.map_or_else(Vec::new, |room| room.threads.roots().collect())
    }

    pub(crate) fn holds_a_thread_below(&self, pane: Pane, seq: u64) -> bool {
        let opened = pane == Pane::Timeline && self.threaded(pane, seq);
        opened && self.boxed_below_its_message(seq)
    }

    pub(crate) fn strip_shows(&self, pane: Pane, seq: u64) -> StripShows {
        let threaded_root = pane == Pane::Timeline && self.threaded(pane, seq);
        let stands = self.has_the_menu((pane, seq)) && !threaded_root;
        match stands {
            true => StripShows::Always,
            false => StripShows::UnderPointer,
        }
    }
}

/// When a message's action strip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripShows {
    /// Always: that of a message the keys chose, or whose menu is open.
    Always,
    /// While the pointer is on its row or on the strip, as the host draws it.
    UnderPointer,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tallest(opening: &ThreadsOpening, room: &str, root: u64) -> f32 {
        opening
            .tallest(room, root, Tallest::MostOfThePane)
            .of(px(1000.))
            .into()
    }

    #[test]
    fn a_thread_opens_at_most_seven_tenths_of_the_pane() {
        let opening = ThreadsOpening::default();
        assert_eq!(tallest(&opening, "a", 1), 700.);
    }

    #[test]
    fn a_drag_that_shortens_starts_from_the_height_drawn_not_the_cap() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..200.);
        opening.drag(("a", 1), -50., Tallest::MostOfThePane, 1000.);
        assert_eq!(tallest(&opening, "a", 1), 150.);
        opening.drag(("a", 1), -30., Tallest::MostOfThePane, 1000.);
        assert_eq!(tallest(&opening, "a", 1), 120.);
    }

    #[test]
    fn a_drag_keeps_the_box_between_a_reply_and_the_whole_pane() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..700.);
        opening.drag(("a", 1), 900., Tallest::MostOfThePane, 1000.);
        assert_eq!(tallest(&opening, "a", 1), 1000.);
        opening.drawn("a", 1, 0.0..1000.);
        opening.drag(("a", 1), -5000., Tallest::MostOfThePane, 1000.);
        assert_eq!(tallest(&opening, "a", 1), SHORTEST_DRAGGED);
    }

    #[test]
    fn a_height_is_the_readers_whatever_is_drawn() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..700.);
        opening.drag(("a", 1), -300., Tallest::MostOfThePane, 1000.);
        for drawn in [0., 80., 0., 400.] {
            opening.drawn("a", 1, 0.0..drawn);
            assert_eq!(tallest(&opening, "a", 1), 400., "drawn {drawn} tall");
        }
    }

    #[test]
    fn a_height_dragged_past_the_replies_shortens_them_at_the_next_drag_up() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..300.);
        opening.drag(("a", 1), 400., Tallest::MostOfThePane, 1000.);
        opening.drag(("a", 1), -20., Tallest::MostOfThePane, 1000.);
        assert_eq!(tallest(&opening, "a", 1), 280.);
    }

    #[test]
    fn a_drag_down_loses_no_step_told_before_the_last_was_drawn() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..700.);
        for _ in 0..4 {
            opening.drag(("a", 1), 50., Tallest::MostOfThePane, 1000.);
        }
        assert_eq!(tallest(&opening, "a", 1), 900.);
    }

    #[test]
    fn a_drag_up_over_replies_no_taller_than_the_shortest_box_chooses_nothing() {
        let mut opening = ThreadsOpening::default();
        for drawn in [0., 60., SHORTEST_DRAGGED] {
            opening.drawn("a", 1, 0.0..drawn);
            opening.drag(("a", 1), -5., Tallest::MostOfThePane, 1000.);
            assert_eq!(tallest(&opening, "a", 1), 700., "drawn {drawn} tall");
        }
    }

    #[test]
    fn each_thread_and_each_rooms_root_keeps_its_own_height() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..700.);
        opening.drag(("a", 1), -100., Tallest::MostOfThePane, 1000.);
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
