//! Specs in messages: a `spec` or `json-render` block drawn by json-render as it streams, the op a
//! reader approves on one sent as the reader (`json_render::sending`), and what settled kept.
use json_render::{KeptSettled, Surfaces};
use view::design::Ladder;
use view::prelude::*;

use crate::Conversation;

pub(crate) type Kept = KeptSettled;

#[derive(Default)]
pub(crate) struct Specs {
    surfaces: Surfaces,
    pub(crate) settled_kept: Option<String>,
}

impl Specs {
    pub(crate) fn keep(&self, kept: Kept) {
        self.surfaces.keep(kept);
    }

    pub(crate) fn kept(&self) -> Kept {
        self.surfaces.kept()
    }
}

pub(crate) fn draw(
    chat: &Conversation,
    key: &str,
    source: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let surface = chat.specs.surfaces.get(key);
    let hooks = json_render::sending(&surface, Conversation::save_settled, cx);
    json_render::render(&surface, key, source, ladder, theme, &hooks, cx)
}

pub(crate) fn revision(chat: &Conversation, message_id: &str) -> u64 {
    let under = format!("chat-message-{message_id}-");
    chat.specs.surfaces.revision_under(&under)
}
