//! A sealed message as conversations holds it for a reader with no key here: one paragraph that
//! says it is sealed. This view opens none, and edits none.
use conversations::{Block, MsgRow};

use crate::Conversation;

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    let holds_only_the_seal = matches!(
        row.blocks.as_slice(),
        [block] if *block == Block::paragraph(conversations::SEALED)
    );
    !row.deleted && holds_only_the_seal
}

impl Conversation {
    pub(crate) fn sealed(&self, place: &str) -> bool {
        let room = self.room.as_ref().filter(|room| room.id == place);
        let sealed = room.and_then(|room| room.sealed.ready());
        sealed.is_some_and(|sealed| *sealed)
    }
}
