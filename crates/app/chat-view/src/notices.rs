//! What the pane tells the host as it settles: the rooms as they land, so their read places go
//! with them (`save_reads`), and the place it shows, on screen or not (`host.showing`, and its
//! visit in the window's history, `history.rs`).
use crate::ChannelInfo;
use crate::state::Page;
use view::prelude::*;

use crate::Chat;

impl Chat {
    pub(crate) fn channels_landed(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        self.channels_arrived(channels, cx);
        self.save_reads(cx);
        self.settle(crate::settle::Moved::CHANNELS, cx);
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.place_shown();
        if self.showing.as_ref() != Some(&showing) {
            self.showing = Some(showing.clone());
            cx.host().notify::<HostShowing>(showing);
        }
        self.settle_visit(cx);
    }

    fn place_shown(&self) -> String {
        let Some(room) = &self.room else {
            return String::new();
        };
        let page = *self.pages().top();
        let touch = self.layout.touch;
        let timeline_shown = !touch || page == Page::Room;
        let thread_shown = !touch || page == Page::Thread;
        match self.thread_beside().filter(|_| thread_shown) {
            Some(root) => format!("{}/{root}", room.id),
            None if timeline_shown => room.id.clone(),
            None => String::new(),
        }
    }
}
