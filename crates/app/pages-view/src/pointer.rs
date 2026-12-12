//! The pointer over a page's blocks: the block it is over or last pressed, and the run it selects
//! by a press on a block, a drag that crosses into another block while a button is held, and a
//! shift-press from the run's anchor.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pointer {
    #[default]
    Up,
    Down {
        from: Option<u64>,
    },
    Across {
        from: u64,
    },
}

impl Pointer {
    pub(crate) fn press(
        self,
        row: Option<u64>,
        shift: bool,
        anchor: Option<u64>,
    ) -> (Pointer, Option<(u64, u64)>) {
        match (row, anchor) {
            (Some(row), Some(anchor)) if shift & (row != anchor) => {
                (Pointer::Across { from: anchor }, Some((anchor, row)))
            }
            (row, _) => (Pointer::Down { from: row }, None),
        }
    }

    pub(crate) fn moved(self, row: u64, held: bool) -> (Pointer, Option<(u64, u64)>) {
        match self {
            _ if !held => (Pointer::Up, None),
            Pointer::Down { from: Some(from) } if from != row => {
                (Pointer::Across { from }, Some((from, row)))
            }
            Pointer::Across { from } => (self, Some((from, row))),
            _ => (self, None),
        }
    }

    pub(crate) fn across(self) -> bool {
        matches!(self, Pointer::Across { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Over {
    pub(crate) row: u64,
    pub(crate) control: bool,
}

impl Over {
    pub(crate) fn hovered(now: Option<Over>, at: Over, entered: bool) -> Option<Over> {
        match entered {
            true => Some(at),
            false if now == Some(at) => None,
            false => now,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    ends: Option<(u64, u64)>,
    ids: Vec<u64>,
}

impl Selection {
    pub(crate) fn new(anchor: u64, head: u64, ids: Vec<u64>) -> Self {
        Selection {
            ends: Some((anchor, head)),
            ids,
        }
    }

    pub(crate) fn ids(&self) -> &[u64] {
        &self.ids
    }

    pub(crate) fn anchor(&self) -> Option<u64> {
        self.ends.map(|(anchor, _)| anchor)
    }

    pub(crate) fn head(&self) -> Option<u64> {
        self.ends.map(|(_, head)| head)
    }

    pub(crate) fn contains(&self, id: &u64) -> bool {
        self.ids.contains(id)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        *self = Selection::default();
    }

    pub(crate) fn take(&mut self) -> Vec<u64> {
        std::mem::take(self).ids
    }
}

#[cfg(test)]
mod tests {
    use super::{Over, Pointer, Selection};

    #[test]
    fn a_block_stays_under_the_pointer_while_it_moves_onto_the_blocks_own_control() {
        let row = Over {
            row: 5,
            control: false,
        };
        let control = Over {
            row: 5,
            control: true,
        };
        let over = Over::hovered(None, row, true);
        assert_eq!(over, Some(row));
        let left_first = Over::hovered(Over::hovered(over, row, false), control, true);
        assert_eq!(left_first, Some(control));
        let entered_first = Over::hovered(Over::hovered(over, control, true), row, false);
        assert_eq!(
            entered_first,
            Some(control),
            "the row's leave keeps its control"
        );
        assert_eq!(Over::hovered(entered_first, control, false), None);
        let next = Over {
            row: 6,
            control: false,
        };
        let moved_on = Over::hovered(Over::hovered(over, next, true), row, false);
        assert_eq!(
            moved_on,
            Some(next),
            "a late leave of the last block keeps the next"
        );
    }

    #[test]
    fn a_drag_selects_once_it_crosses_blocks_and_a_shift_press_selects_from_the_block_in_hand() {
        let (down, span) = Pointer::Up.press(Some(1), false, Some(1));
        assert_eq!((down, span), (Pointer::Down { from: Some(1) }, None));
        assert_eq!(down.moved(1, true), (down, None));
        let (across, span) = down.moved(3, true);
        assert_eq!((across, span), (Pointer::Across { from: 1 }, Some((1, 3))));
        assert_eq!(across.moved(2, true), (across, Some((1, 2))));
        assert!(across.across() & !down.across());
        let (shifted, span) = Pointer::Up.press(Some(5), true, Some(2));
        assert_eq!((shifted, span), (Pointer::Across { from: 2 }, Some((2, 5))));
        assert_eq!(Pointer::Up.press(Some(2), true, Some(2)).1, None);
        let off_rows = Pointer::Up.press(None, true, Some(2)).0;
        assert!(matches!(
            off_rows,
            Pointer::Up | Pointer::Down { from: None }
        ));
        assert_eq!(Pointer::Up.moved(4, true), (Pointer::Up, None));
    }

    #[test]
    fn a_drag_released_where_no_block_hears_it_ends_on_the_next_move_without_a_button() {
        let (down, _) = Pointer::Up.press(Some(1), false, None);
        let (across, _) = down.moved(3, true);
        assert_eq!(across.moved(4, false), (Pointer::Up, None));
        assert_eq!(down.moved(4, false), (Pointer::Up, None));
        assert_eq!(Pointer::Up.moved(4, true), (Pointer::Up, None));
    }

    #[test]
    fn a_selection_keeps_its_anchor_apart_from_its_ids() {
        let mut run = Selection::new(3, 1, vec![1, 2, 3]);
        assert_eq!(
            (run.anchor(), run.head(), run.ids()),
            (Some(3), Some(1), &[1, 2, 3][..])
        );
        assert!(run.contains(&2) & !run.contains(&4));
        assert_eq!(run.take(), [1, 2, 3]);
        assert!(run.is_empty() & run.anchor().is_none());
    }
}
