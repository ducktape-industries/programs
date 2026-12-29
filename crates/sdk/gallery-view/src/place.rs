//! Where a picture stands in what it was posted or asked with, which it opens out of and goes back to.
use view::motion::{Motion, Moves, Timing};
use view::prelude::*;

/// A picture by what it is drawn among and which of them it is: its turn among those that stay as they
/// are, and an id of its own where one taken out moves those after it.
#[derive(Clone, Copy, PartialEq)]
pub struct PicturePlace<'a> {
    pub files: &'a str,
    pub which: u64,
}

/// What a picture's place holds: the picture, by the name it opens under, or nothing while it is
/// seen whole. One beside it keeps its place and has no name, so that only the one opened moves.
pub enum InPlace {
    Named(String),
    Beside,
    Gone,
}

/// The place of the picture seen whole, which stands empty meanwhile.
#[derive(Clone, PartialEq)]
pub struct Up {
    pub(crate) files: String,
    pub(crate) which: u64,
}

const OPENS: Timing = design::along(380, 0, [0.2, 0.0, 0.0, 1.0]);

/// The picture going from its place to whole and back, over all of its view until it has come.
pub fn opens_in_place(name: String) -> Motion {
    Motion {
        moves: Some(Moves {
            timing: OPENS,
            name: Some(name),
            above: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl Up {
    pub fn place(&self) -> PicturePlace<'_> {
        PicturePlace {
            files: &self.files,
            which: self.which,
        }
    }
}

impl PicturePlace<'_> {
    pub fn name(&self) -> String {
        format!("picture/{}/{}", self.files, self.which)
    }

    pub fn holds(&self, seen: Option<PicturePlace<'_>>) -> InPlace {
        match seen.filter(|seen| seen.files == self.files) {
            None => InPlace::Named(self.name()),
            Some(seen) if seen.which == self.which => InPlace::Gone,
            Some(_) => InPlace::Beside,
        }
    }
}
