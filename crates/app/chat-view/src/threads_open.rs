//! Where a thread opens, below its message or in the pane beside the room, as the reader set it
//! on this device; and how tall a thread's replies stand below its message: their own height, at
//! most 70% of the room's pane, until the reader drags its edge; each room's roots apart.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::state::Pointed;
use crate::{Chat, Pane, words};

const OPENS_AT_MOST_OF_THE_PANE: f32 = 0.7;

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ThreadsOpen {
    BelowTheirMessage,
    #[default]
    BesideTheRoom,
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct ThreadsOpening {
    pub(crate) open: ThreadsOpen,
    dragged_to: BTreeMap<String, BTreeMap<u64, f32>>,
    #[serde(skip)]
    drawn_at: BTreeMap<String, BTreeMap<u64, f32>>,
}

impl ThreadsOpening {
    pub(crate) fn below(&self) -> bool {
        self.open == ThreadsOpen::BelowTheirMessage
    }

    pub(crate) fn tallest(&self, room: &str, root: u64, pane: f32) -> f32 {
        let opens_at = pane * OPENS_AT_MOST_OF_THE_PANE;
        at(&self.dragged_to, room, root).unwrap_or(opens_at)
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
            None => at(&self.drawn_at, room, root).unwrap_or(self.tallest(room, root, pane)),
        };
        let to = (from + dy).clamp(0., pane.max(0.));
        (self.dragged_to.entry(room.to_owned()).or_default()).insert(root, to);
    }

    pub(crate) fn shut(&self, room: &str, root: u64) -> bool {
        at(&self.dragged_to, room, root).is_some_and(|tall| tall <= 0.)
    }

    pub(crate) fn closed(&mut self, room: &str, root: u64) {
        if let Some(roots) = self.drawn_at.get_mut(room) {
            roots.remove(&root);
        }
    }
}

fn at(heights: &BTreeMap<String, BTreeMap<u64, f32>>, room: &str, root: u64) -> Option<f32> {
    heights.get(room)?.get(&root).copied()
}

impl Chat {
    fn flip_threads_open(&mut self, cx: &mut Context<Self>) {
        self.threads_open.open = match self.threads_open.open {
            ThreadsOpen::BelowTheirMessage => ThreadsOpen::BesideTheRoom,
            ThreadsOpen::BesideTheRoom => ThreadsOpen::BelowTheirMessage,
        };
        self.close_threads(cx);
        self.save_threads_open(cx);
        cx.notify();
    }
}

pub(crate) struct Shade {
    pub(crate) rest: view::Hsla,
    pub(crate) hover: view::Hsla,
}

pub(crate) fn shade(threaded: bool, theme: &Theme) -> Shade {
    match (threaded, theme.dark) {
        (false, _) => Shade {
            rest: theme.background,
            hover: theme.surface_raised,
        },
        (true, false) => Shade {
            rest: theme.surface_raised,
            hover: theme.surface,
        },
        (true, true) => Shade {
            rest: theme.surface,
            hover: theme.surface_raised,
        },
    }
}

impl Chat {
    pub(crate) fn flat(&self) -> bool {
        self.takes_threads() == Some(false)
    }

    pub(crate) fn threads_below(&self) -> bool {
        self.flat() || self.threads_open.below() || self.inline_post().is_some()
    }

    pub(crate) fn threaded(&self, pane: Pane, seq: u64) -> bool {
        self.threads_below()
            && match pane {
                Pane::Thread(_) => true,
                Pane::Timeline => {
                    (self.room.as_ref()).is_some_and(|room| room.threads.contains_key(&seq))
                }
            }
    }

    pub(crate) fn drawn_to_content(&self, pane: Pane) -> bool {
        match pane {
            Pane::Thread(_) => self.threads_below(),
            Pane::Timeline => self.fits_content(),
        }
    }

    pub(crate) fn list_cap(&self, pane: Pane) -> Option<Pixels> {
        let Pane::Thread(root) = pane else {
            let room = self.room_height() - self.layout.composer;
            return self.fits_content().then(|| px(room.max(0.)));
        };
        let room = (self.room.as_ref()).filter(|_| self.threads_below() && !self.flat())?;
        let height = self.room_place().map_or(0., |room| room.height);
        Some(px(self.threads_open.tallest(&room.id, root, height)))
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

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_threads_open(cx));
    let switch = design::switch(
        "chat-settings-threads-switch",
        words::THREADS_BELOW,
        chat.threads_open.below(),
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-threads",
        words::THREADS_BELOW,
        words::THREADS_BELOW_ABOUT,
        switch,
        ladder,
        theme,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_open_beside_the_room_until_the_reader_sets_otherwise() {
        assert!(!ThreadsOpening::default().below());
    }

    #[test]
    fn a_thread_opens_at_most_seven_tenths_of_the_pane() {
        let opening = ThreadsOpening::default();
        assert_eq!(opening.tallest("a", 1, 1000.), 700.);
    }

    #[test]
    fn a_first_drag_starts_from_the_height_drawn_not_the_cap() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 200., true);
        opening.drag("a", 1, -50., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 150.);
        opening.drag("a", 1, -30., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 120.);
    }

    #[test]
    fn a_drag_keeps_the_replies_between_nothing_and_the_whole_pane() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 600., true);
        opening.drag("a", 1, 900., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 1000.);
        opening.drag("a", 1, -5000., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 0.);
    }

    #[test]
    fn a_height_dragged_past_the_replies_settles_on_them_once_they_are_read() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 300., true);
        opening.drag("a", 1, 400., 1000.);
        opening.drawn("a", 1, 80., false);
        assert_eq!(opening.tallest("a", 1, 1000.), 700.);
        opening.drawn("a", 1, 320., true);
        assert_eq!(opening.tallest("a", 1, 1000.), 320.);
        opening.drag("a", 1, -20., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 300.);
    }

    #[test]
    fn each_thread_keeps_its_own_height() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 300., true);
        opening.drawn("a", 2, 300., true);
        opening.drag("a", 1, -100., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 200.);
        assert_eq!(opening.tallest("a", 2, 1000.), 700.);
    }

    #[test]
    fn the_same_root_in_another_room_is_another_thread() {
        let mut opening = ThreadsOpening::default();
        opening.drawn("a", 1, 300., true);
        opening.drag("a", 1, -100., 1000.);
        assert_eq!(
            opening.tallest("b", 1, 1000.),
            700.,
            "room b's root 1 opens at the cap"
        );
        opening.drawn("b", 1, 50., true);
        assert_eq!(
            opening.tallest("a", 1, 1000.),
            200.,
            "drawing b leaves a's height"
        );
        opening.drag("b", 1, 10., 1000.);
        assert_eq!(opening.tallest("b", 1, 1000.), 60.);
        assert_eq!(opening.tallest("a", 1, 1000.), 200.);
    }
}
