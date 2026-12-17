//! What the pane tells the host as it settles: the rooms as they land, so their read places go
//! with them (`save_reads`), and the place it is showing (`host.showing`, and its visit in the
//! window's history, `history.rs`).
use crate::ChannelInfo;
use view::prelude::*;

use crate::Chat;

impl Chat {
    pub(crate) fn channels_landed(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        self.channels_arrived(channels, cx);
        self.save_reads(cx);
        self.settle(crate::settle::Moved::CHANNELS, cx);
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.reads.places.screen.clone();
        if self.showing.as_ref() != Some(&showing) {
            self.showing = Some(showing.clone());
            cx.host().notify::<HostShowing>(showing);
        }
        self.settle_visit(cx);
    }
}
