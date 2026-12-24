//! What draws itself once: a part plays while it stands on screen for the first time and rests from
//! then on, so one that is scrolled away and back, or shown again, stands drawn.
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use crate::App;
use crate::context::Render;

enum Part {
    Plays { drawn: u64 },
    Rests,
}

/// Which parts have drawn themselves, asked in every render that draws them.
pub struct Once<Id>(RefCell<HashMap<Id, Part>>);

impl<Id> Default for Once<Id> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<Id: Eq + Hash> Once<Id> {
    pub fn plays(&self, part: Id, cx: &App) -> bool {
        self.plays_in(cx.render_now(), part)
    }

    fn plays_in(&self, render: impl Into<Render>, part: Id) -> bool {
        let render = render.into();
        let mut parts = self.0.borrow_mut();
        let part = (parts.entry(part)).or_insert(Part::Plays { drawn: render.at });
        let plays = match part {
            Part::Plays { drawn } => render.follows(*drawn),
            Part::Rests => false,
        };
        *part = match plays {
            true => Part::Plays { drawn: render.at },
            false => Part::Rests,
        };
        plays
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_plays_while_it_stands_and_rests_when_it_is_shown_again() {
        let once = Once::default();
        assert!(once.plays_in(4u64, "bar"));
        assert!(once.plays_in(4u64, "bar"), "asked twice in one render");
        assert!(once.plays_in(5u64, "bar"));
        assert!(!once.plays_in(7u64, "bar"), "render 6 did not draw it");
        assert!(!once.plays_in(8u64, "bar"));
    }

    #[test]
    fn a_part_that_comes_later_plays_beside_ones_that_rest() {
        let once = Once::default();
        assert!(once.plays_in(1u64, "first"));
        assert!(!once.plays_in(3u64, "first"));
        assert!(once.plays_in(3u64, "second"));
    }
}
