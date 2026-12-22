//! A block of chat or of conversations, or `None` when any may have been missed: each read asks it
//! whether it wrote what the read reads, as its own program declares it.
use view::methods::Change;

#[derive(Clone, Copy)]
pub(crate) enum Heard<'a> {
    Chat(Option<&'a Change>),
    Talk(Option<&'a Change>),
}

impl<'a> Heard<'a> {
    pub(crate) fn chat_missed(self) -> bool {
        matches!(self, Heard::Chat(None))
    }

    pub(crate) fn talk_missed(self) -> bool {
        matches!(self, Heard::Talk(None))
    }

    pub(crate) fn chat_keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Chat(Some(change)) => &change.keys,
            Heard::Chat(None) | Heard::Talk(_) => &[],
        }
    }

    pub(crate) fn talk_keys(self) -> &'a [Vec<u8>] {
        match self {
            Heard::Talk(Some(change)) => &change.keys,
            Heard::Talk(None) | Heard::Chat(_) => &[],
        }
    }
}

impl Heard<'_> {
    pub(crate) fn touches(self, read: &dyn program::Reads) -> bool {
        let reads = |program: &str| {
            let under = read.read_under(program);
            under.is_none_or(|under| !under.is_empty())
        };
        match self {
            Heard::Chat(Some(change)) => change.touches::<::chat_contract::Contract, _>(read),
            Heard::Talk(Some(change)) => {
                change.touches::<::conversations_contract::Contract, _>(read)
            }
            Heard::Chat(None) => reads(::chat_contract::PROGRAM),
            Heard::Talk(None) => reads(::conversations_contract::PROGRAM),
        }
    }
}
