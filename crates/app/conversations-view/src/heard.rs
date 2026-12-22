//! A block of conversations, or a reopened link that moved everything (`Whole`): each read asks it
//! whether it wrote what the read reads, as conversations declares it.
use view::methods::Change;

#[derive(Clone, Copy)]
pub(crate) enum Heard<'a> {
    Whole,
    Block(&'a Change),
}

impl<'a> Heard<'a> {
    pub(crate) fn of(change: Option<&'a Change>) -> Self {
        change.map_or(Heard::Whole, Heard::Block)
    }

    pub(crate) fn whole(self) -> bool {
        matches!(self, Heard::Whole)
    }

    pub(crate) fn keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Whole => &[],
            Heard::Block(change) => &change.keys,
        }
    }
}

impl Heard<'_> {
    pub(crate) fn touches(self, read: &dyn program::Reads) -> bool {
        match self {
            Heard::Whole => true,
            Heard::Block(change) => change.touches::<::conversations_contract::Contract, _>(read),
        }
    }
}
