//! Which rows of a list just arrived and each one's place among them, so a list that is on screen
//! brings its new rows in one after another and one that is first shown stands still.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::App;
use crate::context::Render;

/// What a list drew last, asked for its arrivals each time it is drawn.
pub struct Arrivals<Id>(RefCell<Drawn<Id>>);

struct Drawn<Id> {
    stood: Stood,
    rows: HashSet<Id>,
    turns: HashMap<Id, usize>,
}

impl<Id> Default for Arrivals<Id> {
    fn default() -> Self {
        Self(RefCell::new(Drawn {
            stood: Stood::default(),
            rows: HashSet::new(),
            turns: HashMap::new(),
        }))
    }
}

impl<Id: Clone + Eq + Hash> Arrivals<Id> {
    pub fn turns(&self, rows: impl IntoIterator<Item = Id>, cx: &App) -> HashMap<Id, usize> {
        self.turns_in(cx.render_now(), usize::MAX, rows)
    }

    pub fn turns_of_first(
        &self,
        drawn: usize,
        rows: impl IntoIterator<Item = Id>,
        cx: &App,
    ) -> HashMap<Id, usize> {
        self.turns_in(cx.render_now(), drawn, rows)
    }

    fn turns_in(
        &self,
        render: impl Into<Render>,
        first: usize,
        rows: impl IntoIterator<Item = Id>,
    ) -> HashMap<Id, usize> {
        let rows: Vec<Id> = rows.into_iter().collect();
        let mut drawn = self.0.borrow_mut();
        if !drawn.stood.through(render) {
            drawn.rows.clear();
        }
        let shown = &rows[..rows.len().min(first)];
        let new = shown.iter().filter(|row| !drawn.rows.contains(*row));
        let came: HashMap<Id, usize> = new.cloned().zip(0..).collect();
        match (drawn.rows.is_empty(), came.is_empty()) {
            (true, _) => drawn.turns.clear(),
            (false, true) => {
                let shown: HashSet<&Id> = shown.iter().collect();
                drawn.turns.retain(|row, _| shown.contains(row));
            }
            (false, false) => drawn.turns = came,
        }
        drawn.rows = rows.into_iter().collect();
        drawn.turns.clone()
    }
}

/// The render that last drew a part, by which the next one knows whether the part stood on screen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stood(Option<u64>);

impl Stood {
    pub fn until(&mut self, cx: &App) -> bool {
        self.through(cx.render_now())
    }

    pub(super) fn through(&mut self, render: impl Into<Render>) -> bool {
        let render = render.into();
        let last = self.0.replace(render.at);
        last.is_some_and(|last| render.follows(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(arrivals: &Arrivals<u8>, render: u64, rows: &[u8]) -> Vec<(u8, usize)> {
        turns_of_first(arrivals, usize::MAX, render, rows)
    }

    fn turns_of_first(
        arrivals: &Arrivals<u8>,
        drawn: usize,
        render: u64,
        rows: &[u8],
    ) -> Vec<(u8, usize)> {
        let turns = arrivals.turns_in(render, drawn, rows.iter().copied());
        let mut turns: Vec<_> = turns.into_iter().collect();
        turns.sort_by_key(|(_, turn)| *turn);
        turns
    }

    #[test]
    fn rows_first_shown_stand_still_and_later_ones_come_in_turn() {
        let arrivals = Arrivals::default();
        assert_eq!(turns(&arrivals, 4, &[]), []);
        assert_eq!(turns(&arrivals, 5, &[1, 2]), []);
        assert_eq!(turns(&arrivals, 6, &[3, 1, 4, 2]), [(3, 0), (4, 1)]);
    }

    #[test]
    fn a_batch_keeps_its_turns_until_the_next_arrives() {
        let arrivals = Arrivals::default();
        turns(&arrivals, 1, &[1, 2]);
        turns(&arrivals, 2, &[3, 1, 2]);
        assert_eq!(turns(&arrivals, 2, &[3, 1, 2]), [(3, 0)], "asked twice");
        assert_eq!(turns(&arrivals, 3, &[2, 3]), [(3, 0)]);
        assert_eq!(turns(&arrivals, 4, &[2, 3, 1]), [(1, 0)]);
    }

    #[test]
    fn a_row_past_the_drawn_ones_stands_still_once_it_is_drawn() {
        let arrivals = Arrivals::default();
        turns_of_first(&arrivals, 2, 1, &[1]);
        assert_eq!(turns_of_first(&arrivals, 2, 2, &[1, 2, 3]), [(2, 0)]);
        assert_eq!(turns_of_first(&arrivals, 3, 3, &[1, 2, 3]), [(2, 0)]);
    }

    #[test]
    fn a_row_put_out_of_sight_and_drawn_again_stands_still() {
        let arrivals = Arrivals::default();
        turns_of_first(&arrivals, 2, 1, &[1]);
        assert_eq!(turns_of_first(&arrivals, 2, 2, &[1, 2]), [(2, 0)]);
        assert_eq!(turns_of_first(&arrivals, 1, 3, &[1, 2]), []);
        assert_eq!(turns_of_first(&arrivals, 2, 4, &[1, 2]), []);
    }

    #[test]
    fn a_list_shown_again_stands_still() {
        let arrivals = Arrivals::default();
        turns(&arrivals, 1, &[1]);
        assert_eq!(turns(&arrivals, 2, &[1, 2]), [(2, 0)]);
        assert_eq!(turns(&arrivals, 4, &[1, 2, 3]), [], "render 3 drew no list");
    }

    #[test]
    fn a_part_stood_only_where_the_last_render_drew_it() {
        let mut stood = Stood::default();
        assert!(!stood.through(1u64), "no render came before the first");
        assert!(stood.through(1u64), "asked twice");
        assert!(stood.through(2u64));
        assert!(!stood.through(4u64), "render 3 drew without it");
        assert!(stood.through(5u64));
    }
}
