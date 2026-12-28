//! The place of one row in the app's search window ([`wire::Node::SpotlightRow`]), for the view the
//! person picked to lay it out.
use crate::element::wire_id;
use crate::{Element, ElementId, IntoElement, Lowering, wire};

/// Where the host draws the row that [`SpotlightFound`](crate::methods::SpotlightFound), or the agent
/// that [`SpotlightAsk`](crate::methods::SpotlightAsk), numbers `row`, as wide as the place it is in.
/// Needs [`Capability::Spotlight`](crate::methods::Capability::Spotlight).
pub struct PlacedRow {
    row: u64,
}

pub fn spotlight_row(row: u64) -> PlacedRow {
    PlacedRow { row }
}

impl Element for PlacedRow {
    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Integer(self.row))
    }

    fn lower(self: Box<Self>, _: &mut Lowering<'_>) -> wire::Node {
        wire::Node::SpotlightRow {
            id: wire_id(ElementId::Integer(self.row)),
            row: self.row,
        }
    }
}

impl IntoElement for PlacedRow {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
