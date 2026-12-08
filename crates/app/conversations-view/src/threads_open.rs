//! A thread open below its message: how tall its box stands, seven tenths of the conversation's
//! pane until the reader drags its edge; each conversation's roots apart.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::state::Pointed;
use crate::{Conversation, Pane};

const OPENS_AT_OF_THE_PANE: f32 = 0.7;

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct ThreadsOpening {
    dragged_to: BTreeMap<String, BTreeMap<u64, f32>>,
}

impl ThreadsOpening {
    pub(crate) fn tallest(&self, room: &str, root: u64, pane: f32) -> f32 {
        at(&self.dragged_to, room, root).unwrap_or(pane * OPENS_AT_OF_THE_PANE)
    }

    pub(crate) fn drag(&mut self, room: &str, root: u64, dy: f32, pane: f32) {
        let to = (self.tallest(room, root, pane) + dy).clamp(0., pane.max(0.));
        (self.dragged_to.entry(room.to_owned()).or_default()).insert(root, to);
    }

    pub(crate) fn shut(&self, room: &str, root: u64) -> bool {
        at(&self.dragged_to, room, root).is_some_and(|tall| tall <= 0.)
    }
}

fn at(heights: &BTreeMap<String, BTreeMap<u64, f32>>, room: &str, root: u64) -> Option<f32> {
    heights.get(room)?.get(&root).copied()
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

impl Conversation {
    pub(crate) fn flat(&self) -> bool {
        (self.room.as_ref()).is_some_and(|room| !crate::place::threads(&room.id))
    }

    pub(crate) fn threaded(&self, pane: Pane, seq: u64) -> bool {
        match pane {
            Pane::Thread(_) => true,
            Pane::Timeline => {
                (self.room.as_ref()).is_some_and(|room| room.threads.contains_key(&seq))
            }
        }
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

    #[test]
    fn a_thread_opens_at_seven_tenths_of_the_pane_whatever_it_holds() {
        let opening = ThreadsOpening::default();
        assert_eq!(opening.tallest("a", 1, 1000.), 700.);
    }

    #[test]
    fn a_drag_moves_the_box_from_where_it_stands() {
        let mut opening = ThreadsOpening::default();
        opening.drag("a", 1, -50., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 650.);
        opening.drag("a", 1, -30., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 620.);
    }

    #[test]
    fn a_drag_keeps_the_box_between_nothing_and_the_whole_pane() {
        let mut opening = ThreadsOpening::default();
        opening.drag("a", 1, 900., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 1000.);
        opening.drag("a", 1, -5000., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 0.);
        assert!(opening.shut("a", 1));
    }

    #[test]
    fn each_thread_and_each_rooms_root_keeps_its_own_height() {
        let mut opening = ThreadsOpening::default();
        opening.drag("a", 1, -100., 1000.);
        assert_eq!(opening.tallest("a", 1, 1000.), 600.);
        assert_eq!(opening.tallest("a", 2, 1000.), 700.);
        assert_eq!(opening.tallest("b", 1, 1000.), 700.);
    }
}
