//! A block of chat or of conversations, or a reopened link that moved everything (`Whole`):
//! each read asks it whether it wrote what the read reads, as its own program declares it.
use view::methods::Change;

#[derive(Clone, Copy)]
pub(crate) enum Heard<'a> {
    Whole,
    Conversation(&'a Change),
    Talk(&'a Change),
}

impl<'a> Heard<'a> {
    pub(crate) fn chat(change: Option<&'a Change>) -> Self {
        change.map_or(Heard::Whole, Heard::Conversation)
    }

    pub(crate) fn talk(change: Option<&'a Change>) -> Self {
        change.map_or(Heard::Whole, Heard::Talk)
    }

    pub(crate) fn whole(self) -> bool {
        matches!(self, Heard::Whole)
    }

    pub(crate) fn talk_keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Talk(change) => &change.keys,
            Heard::Whole | Heard::Conversation(_) => &[],
        }
    }
}

impl Heard<'_> {
    pub(crate) fn touches(self, read: &dyn program::Reads) -> bool {
        match self {
            Heard::Whole => true,
            Heard::Conversation(change) => change.touches::<::chat::Chat, _>(read),
            Heard::Talk(change) => change.touches::<::conversations::Conversations, _>(read),
        }
    }
}
