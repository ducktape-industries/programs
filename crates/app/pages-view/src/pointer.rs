//! The pointer over a page's blocks: the run it selects by a press on a block, a drag that crosses
//! into another block while a button is held, and a shift-press from the run's anchor. The page
//! hears a press before the block under it does, so a press is on none only once it comes up.
use std::rc::Rc;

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
    pub(crate) fn on_the_page() -> Pointer {
        Pointer::Down { from: None }
    }

    pub(crate) fn press(
        self,
        row: u64,
        shift: bool,
        anchor: Option<u64>,
    ) -> (Pointer, Option<(u64, u64)>) {
        match anchor {
            Some(anchor) if shift & (row != anchor) => {
                (Pointer::Across { from: anchor }, Some((anchor, row)))
            }
            _ => (Pointer::Down { from: Some(row) }, None),
        }
    }

    pub(crate) fn is_on_no_block(self) -> bool {
        matches!(self, Pointer::Down { from: None })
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    ends: Option<(u64, u64)>,
    ids: Rc<Vec<u64>>,
    by_keys: bool,
    moved: Option<String>,
}

impl Selection {
    pub(crate) fn new(anchor: u64, head: u64, ids: Vec<u64>) -> Self {
        Selection {
            ends: Some((anchor, head)),
            ids: Rc::new(ids),
            ..Selection::default()
        }
    }

    pub(crate) fn by_keys(mut self) -> Self {
        self.by_keys = true;
        self
    }

    pub(crate) fn led_by_keys_to(&self, id: u64) -> bool {
        self.led_to() == Some(id)
    }

    pub(crate) fn lands(&mut self, moved: String) {
        self.moved = Some(moved);
    }

    pub(crate) fn moved(&self) -> Option<&str> {
        self.moved.as_deref()
    }

    pub(crate) fn ids(&self) -> &Rc<Vec<u64>> {
        &self.ids
    }

    /// The block the arrows took it to.
    pub(crate) fn led_to(&self) -> Option<u64> {
        self.head().filter(|_| self.by_keys)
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
        Rc::unwrap_or_clone(std::mem::take(self).ids)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{Pointer, Selection};

    #[test]
    fn a_drag_selects_once_it_crosses_blocks_and_a_shift_press_selects_from_the_block_in_hand() {
        let (down, span) = Pointer::Up.press(1, false, Some(1));
        assert_eq!((down, span), (Pointer::Down { from: Some(1) }, None));
        assert_eq!(down.moved(1, true), (down, None));
        let (across, span) = down.moved(3, true);
        assert_eq!((across, span), (Pointer::Across { from: 1 }, Some((1, 3))));
        assert_eq!(across.moved(2, true), (across, Some((1, 2))));
        assert!(across.across() & !down.across());
        let (shifted, span) = Pointer::Up.press(5, true, Some(2));
        assert_eq!((shifted, span), (Pointer::Across { from: 2 }, Some((2, 5))));
        assert_eq!(Pointer::Up.press(2, true, Some(2)).1, None);
        assert_eq!(Pointer::Up.moved(4, true), (Pointer::Up, None));
    }

    #[test]
    fn a_drag_released_where_no_block_hears_it_ends_on_the_next_move_without_a_button() {
        let (down, _) = Pointer::Up.press(1, false, None);
        let (across, _) = down.moved(3, true);
        assert_eq!(across.moved(4, false), (Pointer::Up, None));
        assert_eq!(down.moved(4, false), (Pointer::Up, None));
        assert_eq!(Pointer::Up.moved(4, true), (Pointer::Up, None));
    }

    #[test]
    fn a_press_the_page_hears_is_on_no_block_until_a_block_hears_it_too() {
        let heard = Pointer::on_the_page();
        assert!(heard.is_on_no_block());
        assert_eq!(heard.moved(4, true), (heard, None), "it selects nothing");
        assert!(!heard.press(1, false, None).0.is_on_no_block());
        assert!(!heard.press(1, true, Some(2)).0.is_on_no_block());
        assert!(!Pointer::Up.is_on_no_block());
    }

    #[test]
    fn a_selection_keeps_its_anchor_apart_from_its_ids() {
        let mut run = Selection::new(3, 1, vec![1, 2, 3]);
        assert_eq!(
            (run.anchor(), run.head(), run.ids()),
            (Some(3), Some(1), &Rc::new(vec![1, 2, 3]))
        );
        assert!(run.contains(&2) & !run.contains(&4));
        assert_eq!(run.take(), [1, 2, 3]);
        assert!(run.is_empty() & run.anchor().is_none());
    }
}
