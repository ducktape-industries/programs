//! The pane names the place it shows to the host, on screen or not (`host.showing`, and its visit
//! in the window's history, `history.rs`). Neither that nor listing a room reads its messages.
use crate::{ChannelInfo, Chat, state::Page};
use view::prelude::*;

impl Chat {
    pub(crate) fn channels_landed(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        self.channels_arrived(channels, cx);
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
