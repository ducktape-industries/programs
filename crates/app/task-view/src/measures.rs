//! The sizes an opened task is drawn at: under a finger, and in a column of a window, where they are the
//! ladder's own. The list's are working-view's, which draws the same parts wherever agents are listed.
use view::Rems;
use view::design::{Ladder, Type, rem, space, text};
use view::prelude::*;

pub(crate) const DOES_ACROSS: Rems = rem(176.);

/// How an opened task is drawn: on a page of its own under a finger, or in a column of a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Opened {
    pub(crate) side: Rems,
    pub(crate) title: Type,
    pub(crate) face: Rems,
    pub(crate) name: Type,
    pub(crate) line: Type,
    pub(crate) small: Type,
    pub(crate) section: Type,
    pub(crate) said: Type,
    pub(crate) apart: Rems,
    pub(crate) row: Rems,
}

impl Opened {
    pub(crate) fn of(ladder: &Ladder) -> Self {
        let window = Self {
            side: space::BLOCK,
            title: ladder.title,
            face: rem(40.),
            name: ladder.body,
            line: ladder.secondary,
            small: ladder.caption,
            section: Type::size(text::SECTION),
            said: ladder.secondary,
            apart: rem(14.),
            row: ladder.hit,
        };
        match ladder.touch {
            false => window,
            true => Self {
                title: Type::lined(16., 22.),
                name: Type::lined(15., 20.),
                line: Type::lined(13., 18.),
                small: Type::lined(12., 16.),
                section: Type::lined(17., 22.),
                said: Type::lined(15., 21.),
                apart: rem(18.),
                row: rem(48.),
                ..window
            },
        }
    }
}

/// What an opened task is drawn with, the same for every part of it.
#[derive(Clone, Copy)]
pub(crate) struct OpenedLook {
    pub(crate) sizes: Opened,
    pub(crate) ladder: Ladder,
    pub(crate) theme: Theme,
}
