//! What draws itself once: a part plays while it stands on screen for the first time and rests from
//! then on, so one that is scrolled away and back, or shown again, stands drawn.
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use crate::App;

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
        self.plays_in(cx.renders(), part)
    }

    fn plays_in(&self, render: u64, part: Id) -> bool {
        let mut parts = self.0.borrow_mut();
        let part = parts.entry(part).or_insert(Part::Plays { drawn: render });
        let plays = match part {
            Part::Plays { drawn } => render - *drawn <= 1,
            Part::Rests => false,
        };
        *part = match plays {
            true => Part::Plays { drawn: render },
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
        assert!(once.plays_in(4, "bar"));
        assert!(once.plays_in(4, "bar"), "asked twice in one render");
        assert!(once.plays_in(5, "bar"));
        assert!(!once.plays_in(7, "bar"), "render 6 did not draw it");
        assert!(!once.plays_in(8, "bar"));
    }

    #[test]
    fn a_part_that_comes_later_plays_beside_ones_that_rest() {
        let once = Once::default();
        assert!(once.plays_in(1, "first"));
        assert!(!once.plays_in(3, "first"));
        assert!(once.plays_in(3, "second"));
    }
}
