//! The apps last opened from Resources on this device, a few at most, each in the place it took: one
//! opened again stays where it is, and a new one takes the place of the one opened longest ago.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::{Sidebar, shape};

const PLACES: usize = 4;

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub(crate) struct Recent(Vec<Opened>);

/// An app and which opening was its last, counted over all of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
struct Opened {
    program: String,
    turn: u64,
}

impl Recent {
    pub(crate) fn programs(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|opened| opened.program.as_str())
    }

    /// Whether anything moved: the app opened last, opened again, moves nothing.
    fn open(&mut self, program: &str, is_offered: impl Fn(&str) -> bool) -> bool {
        let newest = self.0.iter().map(|opened| opened.turn).max().unwrap_or(0);
        let turn = newest + 1;
        if let Some(opened) = self.0.iter_mut().find(|opened| opened.program == program) {
            let moves = opened.turn != newest;
            if moves {
                opened.turn = turn;
            }
            return moves;
        }
        let opened = Opened {
            program: program.to_owned(),
            turn,
        };
        let leaves = |opened: &&mut Opened| (is_offered(&opened.program), opened.turn);
        match self.0.len() < PLACES {
            true => self.0.push(opened),
            false => {
                if let Some(oldest) = self.0.iter_mut().min_by_key(leaves) {
                    *oldest = opened;
                }
            }
        }
        true
    }
}

impl Sidebar {
    pub(crate) fn opened_from_resources(&mut self, program: &str, cx: &mut Context<Self>) {
        self.phone.find = None;
        let slot = &self.slot;
        let moved = (self.recent).open(program, |held| {
            slot.offered().any(|row| row.program == held)
        });
        if moved {
            shape::keep_recent(&cx.store(), &self.recent);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(programs: &[&str], gone: &str) -> Vec<String> {
        let mut recent = Recent::default();
        for program in programs {
            recent.open(program, |held| held != gone);
        }
        recent.programs().map(str::to_owned).collect()
    }

    #[test]
    fn a_new_app_takes_the_place_of_the_one_opened_longest_ago() {
        assert_eq!(opened(&["a", "b", "c", "d"], ""), ["a", "b", "c", "d"]);
        assert_eq!(opened(&["a", "b", "c", "d", "a"], ""), ["a", "b", "c", "d"]);
        assert_eq!(
            opened(&["a", "b", "c", "d", "a", "e"], ""),
            ["a", "e", "c", "d"]
        );
    }

    #[test]
    fn an_app_no_longer_offered_gives_its_place_first() {
        assert_eq!(
            opened(&["a", "b", "c", "d", "e"], "c"),
            ["a", "b", "e", "d"]
        );
    }

    #[test]
    fn the_app_opened_last_moves_nothing_when_opened_again() {
        let mut recent = Recent::default();
        assert!(recent.open("a", |_| true));
        assert!(!recent.open("a", |_| true));
        assert!(recent.open("b", |_| true));
        assert!(recent.open("a", |_| true));
    }
}
