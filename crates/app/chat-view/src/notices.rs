//! Pane-side read receipts withdraw notices only for the displayed timeline or thread.
//! Showing routes identify that place; the notifier owns delivery and badges.
use crate::ChannelInfo;
use view::prelude::*;

use crate::Chat;
use crate::notifier::tag;
use conversations::view::Names;

impl Chat {
    pub(crate) fn channels_landed(&mut self, channels: Vec<ChannelInfo>, cx: &mut Context<Self>) {
        self.channels_arrived(channels, cx);
        self.save_reads(cx);
    }

    pub(crate) fn read_place_notices(&self, room: &str, root: Option<u64>, cx: &mut Context<Self>) {
        let (Some(me), Some(info)) = (self.my_account(), self.info(room)) else {
            return;
        };
        let empty = Names::default();
        let names = self.names.ready().unwrap_or(&empty);
        cx.host().notify::<NotifySeen>(crate::notifier::place_tag(
            tag(me, room, &info.channel.name, names),
            root,
        ));
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.reads.places.screen.clone();
        if self.showing.as_ref() != Some(&showing) {
            self.showing = Some(showing.clone());
            cx.host().notify::<HostShowing>(showing);
        }
    }
}
