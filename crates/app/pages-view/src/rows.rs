//! What a list draws, one a row, brought to what it holds now by the rows between those that stay, so
//! that a reader who scrolled is left where they were.
use view::ListState;

pub(crate) struct Rows<Row> {
    held: Vec<Row>,
    pub(crate) list: ListState,
}

impl<Row> Default for Rows<Row> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            list: ListState::default(),
        }
    }
}

impl<Row: PartialEq> Rows<Row> {
    pub(crate) fn held(&self) -> &[Row] {
        &self.held
    }

    pub(crate) fn at(&self, index: usize) -> Option<&Row> {
        self.held.get(index)
    }

    pub(crate) fn bring(&mut self, now: Vec<Row>) {
        let alike = |(was, now): &(&Row, &Row)| was == now;
        let above = self.held.iter().zip(&now).take_while(alike).count();
        let (was, is) = (&self.held[above..], &now[above..]);
        let below = was.iter().rev().zip(is.iter().rev()).take_while(alike);
        let below = below.count();
        let (gone, come) = (was.len() - below, is.len() - below);
        if gone + come > 0 {
            self.list.splice(above..above + gone, come);
        }
        self.held = now;
    }
}
