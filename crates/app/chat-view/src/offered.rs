//! The channels a `#` offers in a conversation's composer: under the workspace folder each is filed
//! in, then the latest spoken in (`channels_spoken.rs`). Both are read as a person starts a `#`, which
//! is answered once they landed.
use view::prelude::*;

use crate::Chat;
use crate::laid::is_coming;

#[derive(Default)]
pub(crate) struct Offered {
    asks: Vec<u64>,
    filed: Option<u64>,
}

impl Chat {
    pub(crate) fn rooms_sought(&mut self, ask: u64, cx: &mut Context<Self>) {
        self.offered.asks.push(ask);
        self.channels_spoken.seek();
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
        if self.channels_spoken.is_sought() | !self.is_filed() {
            return;
        }
        for ask in std::mem::take(&mut self.offered.asks) {
            let rooms = conversations_contract::frame::encode(&self.named_rooms());
            crate::frame::answer(cx.host(), ask, rooms, cx);
        }
    }
}
