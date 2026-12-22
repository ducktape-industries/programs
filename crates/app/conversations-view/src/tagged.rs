//! The posts of the open place that carry one tag, while its embedder names that tag (`Given::tag`,
//! a chat room's filter chip): read through conversations' `TagSearch` a screenful a page, newest
//! first, drawn in the timeline's place.
use conversations_contract::MsgRow;
use conversations_contract::view::Written;
use view::Paged;
use view::prelude::*;

use crate::heard::Heard;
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
        let (host, viewer, screenful) = (cx.host(), self.viewer(), crate::room::screenful(cx));
        let Some(room) = &mut self.room else { return };
        let place = room.id.clone();
        room.filter = tag.map(|tag| {
            let asked = tag.clone();
            let page = move |after| {
                let (host, asked) = (host.clone(), asked.clone());
                let resource = crate::place::resource(&place);
                queries::tagged(host, asked, resource, viewer.clone(), after, screenful)
            };
            let by_seq = |row: &MsgRow| row.seq;
            let pages = Paged::newest_first(page, by_seq, Conversation::filter_pages, cx)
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

    pub(crate) fn reread_filter(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let Some(filter) = &mut room.filter else {
            return;
        };
        let written = (!heard.whole()).then(|| {
            conversations_contract::view::messages_written(
                heard.keys(),
                &crate::place::address(&room.id),
                &self.stored,
            )
        });
        let held = filter.pages.rows();
        let reach = match &written {
            None => Some(held.len()),
            Some(written) if *written == Written::default() => None,
            Some(written) => {
                let replied = written.replies.iter().map(|(_, reply)| *reply);
                let oldest = written.seqs.iter().copied().chain(replied).min();
                let above = |row: &&MsgRow| oldest.is_some_and(|oldest| row.seq > oldest);
                Some(held.iter().take_while(above).count() + 1)
            }
        };
        if let Some(rows) = reach {
            filter.pages.read_top(rows, cx);
        }
    }

    fn filter_moved(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let Some(filter) = &mut room.filter else {
            return;
        };
        filter.stamp = crate::stamped::fresh_stamp();
        let marks = crate::room::marked(filter.pages.rows());
        room.read_marks_of(marks, cx);
    }
}
