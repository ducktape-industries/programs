//! What the pane tells the host as it settles: the rooms as they land, so their read places go
//! with them (`save_reads`), and the place it is showing (`host.showing`).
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
        let shows = (self.room.as_ref())
            .map(|room| crate::place::resource(&room.id))
            .map(|room| view::methods::Shown {
                kind: room.kind,
                id: room.id,
            })
            .unwrap_or_default();
        if self.shows.as_ref() != Some(&shows) {
            self.shows = Some(shows.clone());
            cx.host().notify::<view::methods::HostShows>(shows);
        }
    }
}
