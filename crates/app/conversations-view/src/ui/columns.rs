//! The columns a message stands in, as each design draws it: the room before its face, the face, and
//! the room between the face and the words. What stands under a message or between two keeps to them.
//! And the head it stands under: a reply hung below its message is a comment on it, so its face and
//! its name are a step smaller than those of the room's messages.
use view::Rems;
use view::design::{Face, Ladder, Type, height, space};

use super::{full, message, phone};
use crate::{Conversation, Pane};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Columns {
    pub(crate) edge: Rems,
    pub(crate) face: Rems,
    pub(crate) gap: Rems,
}

impl Columns {
    pub(crate) fn of(chat: &Conversation, pane: Pane, ladder: &Ladder) -> Self {
        let (edge, face, gap) = match (ladder.touch, chat.full_width) {
            (_, true) if chat.layout.narrow() => (space::XS, space::HAIR, space::SM),
            (_, true) => (space::BLOCK, space::HAIR, space::BLOCK),
            (true, false) => (
                space::BLOCK,
                Head::of(chat, pane, ladder).face.side,
                space::MD,
            ),
            (false, false) => (
                message::EDGE,
                Head::of(chat, pane, ladder).face.side,
                space::MD,
            ),
        };
        Self { edge, face, gap }
    }

    pub(crate) fn words(self) -> Rems {
        self.edge + self.face + self.gap
    }

    pub(crate) fn under_the_face(self) -> Rems {
        self.edge + Rems(self.face.0 / 2.)
    }

    /// How far in what hangs below a message is set, for its face to stand where the words begin.
    pub(crate) fn set_in(self) -> Rems {
        self.face + self.gap
    }
}

pub(crate) struct Head {
    pub(crate) face: Face,
    pub(crate) name: Type,
}

impl Head {
    pub(crate) fn of(chat: &Conversation, pane: Pane, ladder: &Ladder) -> Self {
        let is_a_comment = chat.hangs(pane);
        let face = match (is_a_comment, chat.full_width, ladder.touch) {
            (false, true, true) => phone::FULL_FACE,
            (false, true, false) => full::FACE,
            (false, false, true) => ladder.avatar,
            (false, false, false) => message::corners(),
            (true, true, _) => Face::of(height::AVATAR_LG as f32),
            (true, false, true) => ladder.avatar_inline,
            (true, false, false) => ladder.avatar_inline.boxed(space::XXS),
        };
        let name = match (is_a_comment, chat.full_width, ladder.touch) {
            (false, true, true) => ladder.title,
            (false, true, false) => Type::size(full::NAME),
            (true, true, _) | (false, false, _) => ladder.body,
            (true, false, _) => ladder.secondary,
        };
        Self { face, name }
    }
}
