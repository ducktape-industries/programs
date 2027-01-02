//! What the programs a conversation names are called now and what they were called when it was written,
//! and which of them keeps the network's rooms.
use std::ops::Deref;

use conversations_contract::view::Stored;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Programs {
    pub(crate) names: Stored,
    /// The program that keeps the rooms, none where the network has none or before that is read.
    pub(crate) chat: Option<String>,
}

impl Deref for Programs {
    type Target = Stored;

    fn deref(&self) -> &Stored {
        &self.names
    }
}

impl Programs {
    pub(crate) fn keeps_rooms(&self, program: &str) -> bool {
        self.chat.as_deref() == Some(program)
    }

    /// What the messages of the program that keeps the rooms are kept under.
    pub(crate) fn chat_kept(&self) -> Option<&str> {
        Some(self.names.program(self.chat.as_deref()?))
    }

    pub(crate) fn room_link(&self, chain: &str, room: &str) -> Option<String> {
        ducklink::mint(chain, self.chat.as_deref()?, &[room])
    }

    #[cfg(test)]
    pub(crate) fn testing() -> Programs {
        Programs {
            names: Stored::default(),
            chat: Some(::chat::PROGRAM.to_owned()),
        }
    }
}
