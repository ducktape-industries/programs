//! The row a typed menu has picked: the arrows step it one row and stop at the ends, a changed
//! query starts it again on the first row, and the list drawing it scrolls to keep it shown.
use serde::{Deserialize, Serialize};
use view::{ScrollStrategy, UniformListScrollHandle};

use crate::menu::{MenuRow, menu_row_of};

/// Which way an arrow steps the highlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// One row up; the first row stays the first.
    Previous,
    /// One row down; the last row stays the last.
    Next,
}

/// A menu's picked row, kept as its index, and the scroll of the list that draws it.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Highlight {
    index: usize,
    #[serde(skip)]
    scroll: UniformListScrollHandle,
}

impl Highlight {
    pub fn picked(&self, choices: usize) -> Option<usize> {
        let last = choices.checked_sub(1)?;
        Some(self.index.min(last))
    }

    pub fn step(&mut self, step: Step, rows: &[MenuRow]) {
        let choices = (rows.iter())
            .filter(|row| matches!(row, MenuRow::Choice(_)))
            .count();
        let Some(picked) = self.picked(choices) else {
            return;
        };
        let last = choices - 1;
        self.index = match step {
            Step::Previous => picked.saturating_sub(1),
            Step::Next => (picked + 1).min(last),
        };
        let row = menu_row_of(rows, self.index);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    pub fn restart(&mut self) {
        self.index = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
    }

    pub fn scroll(&self) -> &UniformListScrollHandle {
        &self.scroll
    }
}

impl PartialEq for Highlight {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

impl Eq for Highlight {}

impl std::fmt::Debug for Highlight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Highlight").field(&self.index).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_rows;

    #[test]
    fn the_arrows_stop_at_the_ends_and_a_new_query_starts_on_the_first_row() {
        let rows = menu_rows(std::iter::repeat_n(None, 3));
        let mut highlight = Highlight::default();
        assert_eq!(highlight.picked(3), Some(0));
        highlight.step(Step::Previous, &rows);
        assert_eq!(
            highlight.picked(3),
            Some(0),
            "up on the first row stays there"
        );
        for _ in 0..5 {
            highlight.step(Step::Next, &rows);
        }
        assert_eq!(
            highlight.picked(3),
            Some(2),
            "down on the last row stays there"
        );
        assert_eq!(
            highlight.picked(2),
            Some(1),
            "a shorter list keeps the pick on it"
        );
        assert_eq!(highlight.picked(0), None, "nothing to pick picks nothing");
        highlight.restart();
        assert_eq!(highlight.picked(3), Some(0));
    }

    #[test]
    fn a_step_counts_choices_and_not_the_heads_between_them() {
        let rows = menu_rows([Some("people"), Some("people"), Some("agents")]);
        assert_eq!(rows.len(), 5);
        let mut highlight = Highlight::default();
        for _ in 0..5 {
            highlight.step(Step::Next, &rows);
        }
        assert_eq!(highlight.picked(3), Some(2));
        highlight.step(Step::Previous, &rows);
        assert_eq!(highlight.picked(3), Some(1));
    }
}
