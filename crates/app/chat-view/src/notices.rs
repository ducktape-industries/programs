//! The pane names the place it shows to the host, on screen or not (`host.showing`, and its visit
//! in the window's history, `history.rs`). Neither that nor listing a room reads its messages.
use crate::{Chat, state::Page};
use view::prelude::*;

impl Chat {
    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        cx.set_showing(self.place_shown(cx));
        self.settle_visit(cx);
    }

    fn place_shown(&self, cx: &App) -> String {
        let Some(room) = &self.room else {
            return String::new();
        };
        let (touch, page) = (cx.touch(), *self.pages(cx).top());
        let timeline_shown = !touch || page == Page::Room;
        let thread_shown = !touch || page == Page::Thread;
        match self.thread_beside(cx).filter(|_| thread_shown) {
            Some(root) => format!("{}/{root}", room.id),
            None if timeline_shown => room.id.clone(),
            None => String::new(),
        }
    }
}
