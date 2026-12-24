//! A room's tag filters, its `filters` meta: a chip per tag over the room, the chosen one handed to
//! conversations-view (`conversations_contract::frame::Given::tag`), which shows only the posts carrying it.
use view::prelude::*;

use crate::Chat;

pub(crate) const FILTERS: &str = "filters";

impl Chat {
    pub(crate) fn room_filters(&self) -> Vec<String> {
        let Some(value) = self.room_info().and_then(|info| info.meta.get(FILTERS)) else {
            return Vec::new();
        };
        let named = value
            .split(',')
            .map(|tag| tag.trim().trim_start_matches('#').trim());
        let mut tags: Vec<String> = Vec::new();
        for tag in named.filter(|tag| !tag.is_empty()) {
            if !tags.iter().any(|held| held == tag) {
                tags.push(tag.to_owned());
            }
        }
        tags
    }

    pub(crate) fn filtered(&self) -> Option<&str> {
        self.room.as_ref()?.filter.as_deref()
    }

    pub(crate) fn pick_filter(&mut self, tag: Option<String>, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        if room.filter != tag {
            room.filter = tag;
            cx.notify();
        }
    }

    pub(crate) fn settle_filter(&mut self, cx: &mut Context<Self>) {
        let Some(tag) = self.filtered().map(str::to_owned) else {
            return;
        };
        let stands = self.room_info().is_none() || self.room_filters().contains(&tag);
        if stands {
            return;
        }
        if let Some(room) = &mut self.room {
            room.filter = None;
        }
        cx.notify();
    }
}
