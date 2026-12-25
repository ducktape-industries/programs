//! The channels a `#` offers in a conversation's composer: under the workspace folder each is filed
//! in, then the latest spoken in. Both are read as a person starts a `#`, which is answered once
//! they landed.
use std::collections::BTreeMap;

use view::prelude::*;

use crate::Chat;
use crate::laid::is_coming;

#[derive(Default)]
pub(crate) struct Offered {
    asks: Vec<u64>,
    filed: Option<u64>,
    spoken: Option<BTreeMap<String, u64>>,
    reading: Option<Task<()>>,
}

impl Offered {
    pub(crate) fn spoken(&self, room: &str) -> Option<u64> {
        self.spoken.as_ref()?.get(room).copied()
    }
}

impl Chat {
    pub(crate) fn rooms_sought(&mut self, ask: u64, cx: &mut Context<Self>) {
        self.offered.asks.push(ask);
        self.offered.spoken = None;
        cx.notify();
    }

    pub(crate) fn settle_offered(&mut self, cx: &mut Context<Self>) {
        if self.offered.asks.is_empty() | is_coming(&self.channels) {
            return;
        }
        if self.offered.filed != Some(self.laid.rooms()) {
            self.offered.filed = Some(self.laid.rooms());
            self.ask_where_filed(cx);
        }
        if self.offered.spoken.is_none() & self.offered.reading.is_none() {
            self.read_channels_spoken(cx);
        }
        if self.offered.spoken.is_none() | !self.is_filed() {
            return;
        }
        for ask in std::mem::take(&mut self.offered.asks) {
            let rooms = conversations_contract::frame::encode(&self.named_rooms());
            crate::frame::answer(cx.host(), ask, rooms, cx);
        }
    }

    fn read_channels_spoken(&mut self, cx: &mut Context<Self>) {
        let channels = self.channels.ready().into_iter().flatten();
        let resources: Vec<_> = channels
            .filter(|info| !chat_contract::is_direct(&info.channel.id))
            .map(|info| crate::place::resource(&info.channel.id))
            .collect();
        if resources.is_empty() {
            self.offered.spoken = Some(BTreeMap::new());
            return;
        }
        let asked = conversations_contract::ask::SpokenAt { resources };
        let read = cx.host().query(asked);
        self.offered.reading = Some(cx.land(read, |chat, spoken, cx| {
            chat.offered.reading = None;
            let spoken = spoken.unwrap_or_else(|refusal| {
                cx.log_refused("when each channel was last spoken in", &refusal);
                Vec::new()
            });
            chat.offered.spoken = Some(crate::queries::spoken_by_room(spoken));
            cx.notify();
        }));
    }
}
