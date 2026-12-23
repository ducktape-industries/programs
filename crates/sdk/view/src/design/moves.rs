//! What each row of a list showed before what it shows now, so a mark plays once on the row that
//! changed and never on one first shown.
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use crate::prelude::*;

struct Row<Shown> {
    drawn: u64,
    shown: Shown,
    before: Option<Shown>,
}

struct Seen<Id, Shown> {
    render: u64,
    rows: HashMap<Id, Row<Shown>>,
}

/// What each row showed last, asked in every render that draws it for what it showed before.
pub struct Moves<Id, Shown>(RefCell<Seen<Id, Shown>>);

impl<Id, Shown> Default for Moves<Id, Shown> {
    fn default() -> Self {
        Self(RefCell::new(Seen {
            render: 0,
            rows: HashMap::new(),
        }))
    }
}

impl<Id: Clone + Eq + Hash, Shown: Clone + PartialEq> Moves<Id, Shown> {
    pub fn row(&self, id: Id, shown: Shown, cx: &App) -> Option<Shown> {
        self.row_in(cx.renders(), id, shown)
    }

    pub fn of(&self, rows: impl IntoIterator<Item = (Id, Shown)>, cx: &App) -> HashMap<Id, Shown> {
        let before = |(id, shown): (Id, Shown)| Some((id.clone(), self.row(id, shown, cx)?));
        rows.into_iter().filter_map(before).collect()
    }

    fn row_in(&self, render: u64, id: Id, shown: Shown) -> Option<Shown> {
        let mut seen = self.0.borrow_mut();
        if seen.render != render {
            seen.render = render;
            seen.rows.retain(|_, row| render - row.drawn <= 1);
        }
        let before = match seen.rows.remove(&id) {
            Some(row) if row.shown != shown => Some(row.shown),
            Some(row) => row.before,
            None => None,
        };
        let row = Row {
            drawn: render,
            shown,
            before: before.clone(),
        };
        seen.rows.insert(id, row);
        before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn before(moves: &Moves<u8, u32>, render: u64, rows: &[(u8, u32)]) -> Vec<(u8, u32)> {
        let before = |(id, shown): &(u8, u32)| Some((*id, moves.row_in(render, *id, *shown)?));
        rows.iter().filter_map(before).collect()
    }

    #[test]
    fn a_row_first_shown_has_not_moved_and_a_later_value_has() {
        let moves = Moves::default();
        assert_eq!(before(&moves, 4, &[(1, 10), (2, 20)]), []);
        assert_eq!(before(&moves, 5, &[(1, 12), (2, 20), (3, 5)]), [(1, 10)]);
        assert_eq!(before(&moves, 6, &[(1, 9), (2, 20), (3, 5)]), [(1, 12)]);
    }

    #[test]
    fn a_move_stays_with_its_row_until_the_next_and_asking_twice_changes_nothing() {
        let moves = Moves::default();
        before(&moves, 1, &[(1, 10)]);
        assert_eq!(before(&moves, 2, &[(1, 11)]), [(1, 10)]);
        assert_eq!(before(&moves, 2, &[(1, 11)]), [(1, 10)]);
        assert_eq!(before(&moves, 3, &[(1, 11)]), [(1, 10)]);
    }

    #[test]
    fn a_list_shown_again_or_a_row_that_left_starts_afresh() {
        let moves = Moves::default();
        before(&moves, 1, &[(1, 10)]);
        assert_eq!(before(&moves, 3, &[(1, 11)]), [], "render 2 drew no list");
        before(&moves, 4, &[]);
        assert_eq!(before(&moves, 5, &[(1, 12)]), []);
    }

    #[test]
    fn a_row_off_the_screen_starts_afresh_while_the_ones_beside_it_go_on() {
        let moves = Moves::default();
        before(&moves, 1, &[(1, 10), (2, 20)]);
        assert_eq!(before(&moves, 2, &[(2, 21)]), [(2, 20)]);
        assert_eq!(before(&moves, 3, &[(1, 11), (2, 21)]), [(2, 20)]);
    }
}
