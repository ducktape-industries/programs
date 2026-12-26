//! What a piece's handle keeps for the host: the commands a view gave it
//! and a revision that moves with each, for the web page's navigations
//! ([`crate::WebHandle`]) and the microphone's recordings
//! ([`crate::MicHandle`]).
use std::cell::RefCell;

use crate::element::Lowering;

/// The commands since the frame that last carried the piece. The host
/// applies the commands of a revision it has not seen, once.
pub(crate) struct Revised<C> {
    revision: u64,
    commands: Vec<C>,
}

impl<C> Default for Revised<C> {
    fn default() -> Self {
        Self {
            revision: 0,
            commands: Vec::new(),
        }
    }
}

impl<C> Revised<C> {
    pub(crate) fn push(&mut self, command: C) {
        self.revision = self.revision.wrapping_add(1);
        self.commands.push(command);
    }

    /// What the piece being lowered carries of its handle. The commands are told in this frame: what
    /// draws the piece is drawn again in the next, without them.
    pub(crate) fn told(
        handle: Option<&RefCell<Self>>,
        lowering: &mut Lowering<'_>,
    ) -> (u64, Vec<C>) {
        let Some(handle) = handle else {
            return (0, Vec::new());
        };
        let mut handle = handle.borrow_mut();
        if !handle.commands.is_empty() {
            lowering.carries_commands();
        }
        (handle.revision, std::mem::take(&mut handle.commands))
    }
}
