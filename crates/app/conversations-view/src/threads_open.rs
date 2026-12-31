//! A thread open below its message: its replies stand as tall as they are until the box that holds them
//! and what stands under them is as tall as it opens, six tenths of the conversation's pane, and then
//! scroll in what is left, so some of the room always shows around it. Where a card shows the one
//! message the replies alone stand at most a third of it. Once the reader drags the thread's edge a drag
//! alone changes how tall the replies may stand, whatever stands under them: how tall both were drawn is
//! only where a drag begins.
//!
//! What scrolls inside itself under a pane's rows, the text of a field and the work unfolded over it,
//! stands at most three tenths of the pane ([`Share`]). In a box that opens so tall each takes no more
//! than an even part, the replies having one too, and what stands around their words keeps its height.
//! In a pane too short for all of it the box scrolls, so every button in it can be reached.
use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use view::methods::FrameLayout;
use view::prelude::*;
use view::{Fitted, Rems, design};

use crate::{Conversation, Mode, Pane};

const OPENS_AT_MOST_OF_THE_PANE: f32 = 0.6;
/// In a pane this leaves too little of, a reply field and a reply over it fit.
const OPENS_AT_LEAST: Pixels = px(240.);
const OPENS_AT_MOST_IN_A_CARD: f32 = 1. / 3.;
const WRITES_IN_AT_MOST_OF_THE_PANE: f32 = 0.3;
/// What a box as tall as it opens keeps of the replies, whatever stands under them: the bar of formats
/// over an edit's field stands on them.
pub(crate) const KEPT_OF_THE_REPLIES: Rems = design::rem(48.);
const SHORTEST_DRAGGED: f32 = 96.;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct ThreadsOpening {
    chosen: BTreeMap<String, BTreeMap<u64, f32>>,
    #[serde(skip)]
    drawn_at: BTreeMap<String, BTreeMap<u64, Range<f32>>>,
    /// How tall what stands under a thread's replies in its box was drawn.
    #[serde(skip)]
    under: BTreeMap<String, BTreeMap<u64, f32>>,
}

impl ThreadsOpening {
    pub(crate) fn dragged(&self, room: &str, root: u64) -> Option<Tallest> {
        at(&self.chosen, room, root).map(|chosen| Tallest::Dragged(*chosen))
    }

    pub(crate) fn drawn(&mut self, room: &str, root: u64, top_to_foot: Range<f32>) {
        (self.drawn_at.entry(room.to_owned()).or_default()).insert(root, top_to_foot);
    }

    pub(crate) fn drawn_under(&mut self, room: &str, root: u64, tall: f32) {
        (self.under.entry(room.to_owned()).or_default()).insert(root, tall);
    }

    pub(crate) fn drag(&mut self, (room, root): (&str, u64), dy: f32, fit: ListFit, pane: f32) {
        let under = at(&self.under, room, root).copied().unwrap_or(0.);
        let tallest = f32::from(match fit.cap() {
            Some(cap) => cap.of(px(pane)),
            None => box_tallest(px(pane)) - px(under),
        });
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

/// How tall a thread's replies stand at most by themselves: what the reader dragged, or a share of a
/// card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tallest {
    Dragged(f32),
    AThirdOfThePane,
}

impl Tallest {
    pub(crate) fn of(self, pane: Pixels) -> Pixels {
        match self {
            Tallest::Dragged(height) => px(height).min(pane),
            Tallest::AThirdOfThePane => pane * OPENS_AT_MOST_IN_A_CARD,
        }
    }
}

/// How tall a thread's replies and what stands under them open at most, together.
pub(crate) fn box_tallest(pane: Pixels) -> Pixels {
    (pane * OPENS_AT_MOST_OF_THE_PANE).max(OPENS_AT_LEAST)
}

pub(crate) fn capped(list: view::List, cap: Option<Tallest>) -> AnyElement {
    match cap {
        Some(cap) => {
            fitted(list, move |size, style| style.max_h(cap.of(size.height))).into_any_element()
        }
        None => list.into_any_element(),
    }
}

/// How tall what scrolls inside itself under a pane's rows stands at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Share {
    OfThePane,
    /// Of a thread's box as tall as it opens, which so many of them stand in under the replies.
    OfTheBox {
        parts: u8,
    },
}

impl Share {
    pub(crate) fn tallest(self, pane: Pixels) -> Pixels {
        let of_the_pane = pane * WRITES_IN_AT_MOST_OF_THE_PANE;
        match self {
            Share::OfThePane => of_the_pane,
            Share::OfTheBox { parts } => {
                of_the_pane.min(box_tallest(pane) / (f32::from(parts) + 1.))
            }
        }
    }

    pub(crate) fn of<E: IntoElement<Element: Styled>>(self, part: E) -> Fitted<E::Element> {
        fitted(part, move |size, style| {
            style.max_h(self.tallest(size.height))
        })
    }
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
        let Some((room, root)) = self.room.as_ref().zip(boxed) else {
            return in_its_frame;
        };
        let in_a_card = (self.inline_post()).map(|_| Tallest::AThirdOfThePane);
        let cap = self.threads_open.dragged(&room.id, root).or(in_a_card);
        cap.map_or(ListFit::Boxed, ListFit::Capped)
    }

    pub(crate) fn share(&self, pane: Pane) -> Share {
        let boxed = pane
            .root()
            .filter(|_| self.list_fit(pane) == ListFit::Boxed);
        let Some(root) = boxed else {
            return Share::OfThePane;
        };
        let edits = (self.menu.as_ref())
            .is_some_and(|menu| menu.mode == Mode::Editing && menu.pane == pane);
        let in_the_replys_place = self.layout.ladder.touch;
        let edits_beside_the_reply = edits && !in_the_replys_place;
        let unfolds_its_work = match crate::ui::strip::stands(self) {
            true => (self.room.as_ref()).is_some_and(|room| room.under_way == Some(pane)),
            false => crate::ui::foot::is_unfolded(self, root),
        };
        Share::OfTheBox {
            parts: 1 + u8::from(edits_beside_the_reply) + u8::from(unfolds_its_work),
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
        let edited = (self.menu.as_ref()).is_some_and(|menu| menu.mode == Mode::Editing);
        let stands = self.has_the_menu((pane, seq)) && !edited && !threaded_root;
        match stands {
            true => StripShows::Always,
            false => StripShows::UnderPointer,
        }
    }
}

/// When a message's action strip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StripShows {
    /// Always: that of a message the keys chose, or whose menu is open, which an edit is not.
    Always,
    /// While the pointer is on its row or on the strip, as the host draws it.
    UnderPointer,
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: f32 = 1000.;
    const FIELD: f32 = 100.;

    impl ThreadsOpening {
        fn fit(&self, room: &str, root: u64) -> ListFit {
            let dragged = self.dragged(room, root);
            dragged.map_or(ListFit::Boxed, ListFit::Capped)
        }

        fn drags(&mut self, dy: f32) {
            let fit = self.fit("a", 1);
            self.drag(("a", 1), dy, fit, PANE);
        }
    }

    fn drawn(replies: f32) -> ThreadsOpening {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 0.0..replies);
        opening.drawn_under("a", 1, FIELD);
        opening
    }

    fn chosen(opening: &ThreadsOpening, room: &str, root: u64) -> Option<f32> {
        let cap = opening.fit(room, root).cap()?;
        Some(cap.of(px(PANE)).into())
    }

    #[test]
    fn a_thread_and_its_field_open_at_most_six_tenths_of_a_pane_that_is_tall_enough() {
        assert_eq!(box_tallest(px(1000.)), px(600.));
        assert_eq!(box_tallest(px(300.)), px(240.));
    }

    #[test]
    fn what_scrolls_under_the_replies_leaves_them_as_much_of_the_box_as_each_of_it_takes() {
        let rounding = px(0.01);
        for pane in (200..1500).map(|pane| px(pane as f32)) {
            for parts in 1..=3 {
                let each = Share::OfTheBox { parts }.tallest(pane);
                assert!(each <= Share::OfThePane.tallest(pane), "as anywhere else");
                let left = box_tallest(pane) - each * f32::from(parts);
                assert!(each <= left + rounding, "{parts} in {pane:?}");
            }
        }
    }

    #[test]
    fn a_drag_that_shortens_starts_from_the_height_drawn_not_the_cap() {
        let mut opening = drawn(200.);
        opening.drags(-50.);
        assert_eq!(chosen(&opening, "a", 1), Some(150.));
        opening.drags(-30.);
        assert_eq!(chosen(&opening, "a", 1), Some(120.));
    }

    #[test]
    fn a_drag_that_lengthens_starts_where_the_field_in_the_box_leaves_the_replies() {
        let mut opening = drawn(500.);
        opening.drags(40.);
        assert_eq!(chosen(&opening, "a", 1), Some(540.));
    }

    #[test]
    fn a_drag_keeps_the_replies_between_one_and_the_whole_pane() {
        let mut opening = drawn(500.);
        opening.drags(900.);
        assert_eq!(chosen(&opening, "a", 1), Some(PANE));
        opening.drawn("a", 1, 0.0..PANE);
        opening.drags(-5000.);
        assert_eq!(chosen(&opening, "a", 1), Some(SHORTEST_DRAGGED));
    }

    #[test]
    fn a_height_is_the_readers_whatever_is_drawn() {
        let mut opening = drawn(500.);
        opening.drags(-100.);
        for replies in [0., 80., 0., 400.] {
            opening.drawn("a", 1, 0.0..replies);
            opening.drawn_under("a", 1, FIELD + replies);
            assert_eq!(chosen(&opening, "a", 1), Some(400.), "drawn {replies} tall");
        }
    }

    #[test]
    fn a_height_dragged_past_the_replies_shortens_them_at_the_next_drag_up() {
        let mut opening = drawn(300.);
        opening.drags(400.);
        opening.drags(-20.);
        assert_eq!(chosen(&opening, "a", 1), Some(280.));
    }

    #[test]
    fn a_drag_down_loses_no_step_told_before_the_last_was_drawn() {
        let mut opening = drawn(500.);
        for _ in 0..4 {
            opening.drags(50.);
        }
        assert_eq!(chosen(&opening, "a", 1), Some(700.));
    }

    #[test]
    fn a_drag_up_over_replies_no_taller_than_the_shortest_box_chooses_nothing() {
        for replies in [0., 60., SHORTEST_DRAGGED] {
            let mut opening = drawn(replies);
            opening.drags(-5.);
            assert_eq!(chosen(&opening, "a", 1), None, "drawn {replies} tall");
        }
    }

    #[test]
    fn each_thread_and_each_rooms_root_keeps_its_own_height() {
        let mut opening = drawn(500.);
        opening.drags(-100.);
        assert_eq!(chosen(&opening, "a", 1), Some(400.));
        assert_eq!(chosen(&opening, "a", 2), None);
        assert_eq!(chosen(&opening, "b", 1), None);
    }
}

/// How tall a pane's list stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ListFit {
    /// It fills the box it is drawn in and scrolls inside it.
    Fill,
    /// It is as tall as its rows up to the cap, and scrolls past it.
    Capped(Tallest),
    /// It is as tall as its rows until the box it shares with its reply field is full, then shrinks and
    /// scrolls inside it.
    Boxed,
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
            ListFit::Fill | ListFit::Boxed | ListFit::Whole | ListFit::Shrinks => None,
        }
    }

    /// It is a thread's below its message, whose edge the reader drags.
    pub(crate) fn has_an_edge(self) -> bool {
        matches!(self, ListFit::Capped(_) | ListFit::Boxed)
    }
}
