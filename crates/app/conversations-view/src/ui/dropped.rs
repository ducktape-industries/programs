//! Files let go over a pane go to the message its box writes, wherever over the pane they are let
//! go: a room is one pane, a thread open below its message another inside it. A part of a pane that
//! keeps the pointer hides the pane behind it, so it takes the files for its pane
//! ([`keeps_the_pointer`]), and what lights the pane lies over all it holds ([`lit`]).
use std::rc::Rc;

use view::prelude::*;
use view::{Div, Stateful};

use crate::composer::{Handle, Target, dropped};
use crate::ui::phone;
use crate::{Conversation, Pane};

const WASH: f32 = 0.12;

impl Conversation {
    /// The message files let go over `pane` go to: its new message or its reply. None where the
    /// reader may not write, and where an edit stands in that message's place.
    fn files_go_to(&self, pane: Pane) -> Option<Target> {
        let is_written_in = self.may_write() && self.inline_post().is_none();
        let room = self.room.as_ref().filter(|_| is_written_in)?;
        let thread = pane
            .root()
            .filter(|root| !self.flat() || self.alone() == Some(*root));
        let post = Target::to(room, thread);
        let written = match self.layout.ladder.touch {
            true => phone::written(self, thread.map_or(Pane::Timeline, Pane::Thread), post),
            false => post,
        };
        let key = written.key();
        let takes = self.drafts.contains_key(&key) && !Target::edits(&key);
        takes.then_some(written)
    }
}

/// `part`, which hands files let go over it to the message `pane` writes.
pub(crate) fn takes_files(
    chat: &Conversation,
    part: Stateful<Div>,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    let Some(target) = chat.files_go_to(pane) else {
        return part;
    };
    let handle: Handle<Conversation> =
        Rc::new(move |chat, event, window, cx| chat.composer(target.clone(), event, window, cx));
    part.on_file_drop(dropped(&handle, cx))
}

/// `part` of `pane`, which keeps the press and the hover from what is behind it. Files let go over
/// it go where the rest of the pane sends them.
pub(crate) fn keeps_the_pointer(
    chat: &Conversation,
    part: Stateful<Div>,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    takes_files(chat, part.block_mouse_except_scroll(), pane, cx)
}

/// What lights `pane` whole while files are dragged over it: the last thing it holds, over all the
/// rest, and nothing to the pointer.
pub(crate) fn lit(chat: &Conversation, pane: Pane, theme: &Theme) -> Option<Div> {
    chat.files_go_to(pane)?;
    let edge = theme.primary;
    let layer = div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(edge.opacity(0.));
    Some(layer.file_drag_over(move |style| style.border_color(edge).bg(edge.opacity(WASH))))
}
