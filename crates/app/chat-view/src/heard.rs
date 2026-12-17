//! A block of chat or of conversations, or a reopened link that moved everything (`Whole`):
//! each read asks it whether it wrote what the read reads, as its own program declares it.
use view::methods::Change;

#[derive(Clone, Copy)]
pub(crate) enum Heard<'a> {
    Whole,
    Chat(&'a Change),
    Talk(&'a Change),
}

impl<'a> Heard<'a> {
    pub(crate) fn chat(change: Option<&'a Change>) -> Self {
        change.map_or(Heard::Whole, Heard::Chat)
    }

    pub(crate) fn talk(change: Option<&'a Change>) -> Self {
        change.map_or(Heard::Whole, Heard::Talk)
    }

    pub(crate) fn whole(self) -> bool {
        matches!(self, Heard::Whole)
    }

    pub(crate) fn chat_keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Chat(change) => &change.keys,
            Heard::Whole | Heard::Talk(_) => &[],
        }
    }

    pub(crate) fn talk_keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Talk(change) => &change.keys,
            Heard::Whole | Heard::Chat(_) => &[],
        }
    }
}

impl Heard<'_> {
    pub(crate) fn touches(self, read: &dyn program::Reads) -> bool {
        match self {
            Heard::Whole => true,
            Heard::Chat(change) => change.touches::<::chat::Chat, _>(read),
            Heard::Talk(change) => change.touches::<::conversations::Conversations, _>(read),
        }
    }

    pub(crate) fn seats_moved(self, reader: ::chat::Principal) -> bool {
        let seats = ::chat::ask::Seated {
            principal: reader,
            channel_ids: Vec::new(),
        };
        self.touches(&seats)
    }
}
