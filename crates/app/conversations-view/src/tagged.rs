//! The posts of the open place that carry one tag, while its embedder names that tag (`Given::tag`,
//! a chat room's filter chip): read through conversations' `TagSearch` a screenful a page, newest
//! first, drawn in the timeline's place.
use conversations_contract::MsgRow;
use view::Paged;
use view::prelude::*;

use crate::{Conversation, queries};

pub(crate) struct Filter {
    pub(crate) tag: String,
    pub(crate) pages: Paged<MsgRow, Conversation>,
    pub(crate) stamp: u64,
}

impl Conversation {
    pub(crate) fn filtered(&self) -> Option<&Filter> {
        self.room.as_ref()?.filter.as_ref()
    }

    fn filter_pages(&mut self) -> Option<&mut Paged<MsgRow, Conversation>> {
        Some(&mut self.room.as_mut()?.filter.as_mut()?.pages)
    }

    pub(crate) fn settle_filter(&mut self, cx: &mut Context<Self>) {
        let held = self.filtered().map(|filter| filter.tag.clone());
        let settled = self.room.is_none() || held == self.tag;
        if settled {
            return;
        }
        let tag = self.tag.clone();
        let (viewer, screenful) = (self.viewer(), crate::room::screenful(cx));
        let Some(room) = &mut self.room else { return };
        let place = room.id.clone();
        room.filter = tag.map(|tag| {
            let asked = tag.clone();
            let page = move |reading: &view::Reading, after| {
                let (host, asked) = (reading.host(), asked.clone());
                let resource = crate::place::resource(&place);
                queries::tagged(host, asked, resource, viewer.clone(), after, screenful)
            };
            let pages = Paged::new(page, Conversation::filter_pages, cx)
                .on_moved(Conversation::filter_moved);
            Filter {
                tag,
                pages,
                stamp: crate::stamped::fresh_stamp(),
            }
        });
        cx.notify();
    }

    pub(crate) fn filter_more(&mut self, cx: &mut Context<Self>) {
        let Some(pages) = self.filter_pages() else {
            return;
        };
        let asks = pages.goes_on() && !pages.is_reading_more();
        if !asks {
            return;
        }
        let held = pages.rows().len();
        pages.show(held..held + 1, cx);
        cx.notify();
    }

    pub(crate) fn retry_filter(&mut self, cx: &mut Context<Self>) {
        if let Some(pages) = self.filter_pages() {
            pages.reread(cx);
        }
    }

    fn filter_moved(&mut self, _: &mut Context<Self>) {
        if let Some(filter) = self.room.as_mut().and_then(|room| room.filter.as_mut()) {
            filter.stamp = crate::stamped::fresh_stamp();
        }
    }
}
