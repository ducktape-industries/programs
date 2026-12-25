//! The columns a message stands in, as each design draws it: the room before its face, the face, and
//! the room between the face and the words. What stands under a message or between two keeps to them.
use view::Rems;
use view::design::{Ladder, space};

use crate::Conversation;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Columns {
    pub(crate) edge: Rems,
    pub(crate) face: Rems,
    pub(crate) gap: Rems,
}

impl Columns {
    pub(crate) fn of(chat: &Conversation, ladder: &Ladder) -> Self {
        let (edge, face, gap) = match (ladder.touch, chat.full_width) {
            (_, true) if chat.layout.narrow() => (space::XS, space::HAIR, space::SM),
            (_, true) => (space::BLOCK, space::HAIR, space::BLOCK),
            (true, false) => (space::BLOCK, ladder.avatar.side, space::MD),
            (false, false) => (super::message::EDGE, super::message::FACE, space::MD),
        };
        Self { edge, face, gap }
    }

    pub(crate) fn words(self) -> Rems {
        self.edge + self.face + self.gap
    }

    pub(crate) fn under_the_face(self) -> Rems {
        self.edge + Rems(self.face.0 / 2.)
    }
}
