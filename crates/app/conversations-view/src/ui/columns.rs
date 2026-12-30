//! The columns a message stands in, as each design draws it: the room before its face, the face, and
//! the room between the face and the words. What stands under a message or between two keeps to them.
//! And the head it stands under: a reply hung below its message is a comment on it, so its head is a
//! step smaller than the room's. Its face is smaller everywhere, and its name too, but on a phone where
//! words take the whole width: there the names are one size, and a reply's head is one line, not two.
use view::Rems;
use view::design::{Face, Ladder, Type, height, space};

use super::{full, message};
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
    pub(crate) told: Told,
}

/// The least that a badge, a status and how an agent stands are cut to in a head: "Agent" is still
/// read whole.
pub(crate) const CUT_TO: Rems = view::design::rem(56.);
/// A head shares what it lacks by these, a name's being 1, so the badge is at its least before the
/// words after a name lose a hair of their width, and they are gone before the name does.
pub(crate) const BADGE_YIELDS: f32 = 1e10;
pub(crate) const ORIGIN_YIELDS: f32 = 1e5;

/// Where a head says when its post was written and what else is told of it, or that its author types.
#[derive(Clone, Copy)]
pub(crate) enum Told {
    BesideTheName,
    UnderTheName,
}

impl Head {
    pub(crate) fn of(chat: &Conversation, pane: Pane, ladder: &Ladder) -> Self {
        let is_a_comment = chat.hangs(pane);
        let face = match (is_a_comment, chat.full_width, ladder.touch) {
            (false, _, true) => ladder.avatar,
            (false, true, false) => full::FACE,
            (false, false, false) => message::corners(),
            (true, true, _) => Face::of(height::AVATAR_LG as f32),
            (true, false, true) => ladder.avatar_inline,
            (true, false, false) => ladder.avatar_inline.boxed(space::XXS),
        };
        let name = match (is_a_comment, chat.full_width, ladder.touch) {
            (false, true, false) => Type::size(full::NAME),
            (true, true, _) | (false, _, _) => ladder.body,
            (true, false, _) => ladder.secondary,
        };
        let told = match (is_a_comment, chat.full_width, ladder.touch) {
            (false, true, true) => Told::UnderTheName,
            _ => Told::BesideTheName,
        };
        Self { face, name, told }
    }

    pub(crate) fn height(&self, ladder: &Ladder) -> Rems {
        match self.told {
            Told::BesideTheName => self.face.side,
            Told::UnderTheName => self.name.line_h() + ladder.caption.line_h(),
        }
    }
}
