//! When each channel was last spoken in: what orders the channels a `#` offers (`offered.rs`) and says
//! which rooms the board shows first (`rooms_board.rs`). It is read as either is asked for, and what
//! landed is kept until a later read lands: a standing question would wake the view at every post in
//! every channel.
use std::collections::BTreeMap;

use view::prelude::*;

use crate::Chat;
use crate::laid::is_coming;

#[derive(Default)]
pub(crate) struct ChannelsSpoken {
    times: Option<BTreeMap<String, u64>>,
    is_sought: bool,
    reading: Option<Task<()>>,
}

impl ChannelsSpoken {
    /// As last answered, `None` before the first read ended.
    pub(crate) fn times(&self) -> Option<&BTreeMap<String, u64>> {
        self.times.as_ref()
    }

    pub(crate) fn is_sought(&self) -> bool {
        self.is_sought
    }

    pub(crate) fn seek(&mut self) {
        self.is_sought = true;
    }
}

impl Chat {
    pub(crate) fn settle_channels_spoken(&mut self, cx: &mut Context<Self>) {
        let waits = is_coming(&self.channels) | self.channels_spoken.reading.is_some();
        if !self.channels_spoken.is_sought | waits {
            return;
        }
        let Some(channels) = self.channels.ready() else {
            self.channels_spoken.is_sought = false;
            return;
        };
        let resources: Vec<_> = (channels.iter())
            .filter(|info| !chat_contract::is_direct(&info.channel.id))
            .map(|info| crate::place::resource(&info.channel.id))
            .collect();
        if resources.is_empty() {
            self.channels_spoken_read(Some(BTreeMap::new()), cx);
            return;
        }
        let read = cx
            .host()
            .query(conversations_contract::ask::SpokenAt { resources });
        self.channels_spoken.reading = Some(cx.land(read, |chat, spoken, cx| {
            if let Err(refusal) = &spoken {
                cx.log_refused("when each channel was last spoken in", refusal);
            }
            chat.channels_spoken_read(spoken.ok().map(crate::queries::spoken_by_room), cx);
        }));
    }

    /// A read ended. One that was refused answers nothing, and what stood stands on.
    fn channels_spoken_read(
        &mut self,
        answered: Option<BTreeMap<String, u64>>,
        cx: &mut Context<Self>,
    ) {
        let stood = self.channels_spoken.times.take();
        self.channels_spoken = ChannelsSpoken {
            times: Some(answered.or(stood).unwrap_or_default()),
            ..ChannelsSpoken::default()
        };
        self.laid.board_moved();
        cx.notify();
    }
}
