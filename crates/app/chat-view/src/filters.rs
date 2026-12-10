//! A room's tag filters, its `filters` meta: a chip per tag over the timeline, each showing only
//! the room's posts carrying that tag, read through chat's `TagSearch` a screenful a page.
use crate::heard::Heard;
use conversations::MsgRow;
use conversations::view::Written;
use view::Paged;
use view::prelude::*;

use crate::{Chat, queries};

pub(crate) const FILTERS: &str = "filters";

pub(crate) struct Filter {
    pub(crate) tag: String,
    pub(crate) pages: Paged<MsgRow, Chat>,
    pub(crate) stamp: u64,
}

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

    pub(crate) fn filtered(&self) -> Option<&Filter> {
        self.room.as_ref()?.filter.as_ref()
    }

    fn filter_pages(&mut self) -> Option<&mut Paged<MsgRow, Chat>> {
        Some(&mut self.room.as_mut()?.filter.as_mut()?.pages)
    }

    pub(crate) fn older_loading(&self) -> bool {
        match (self.room.as_ref(), self.filtered()) {
            (_, Some(filter)) => filter.pages.is_reading_more(),
            (Some(room), None) => room.older.is_some(),
            (None, None) => false,
        }
    }

    pub(crate) fn pick_filter(&mut self, tag: Option<String>, cx: &mut Context<Self>) {
        let held = self.filtered().map(|filter| filter.tag.clone());
        if held == tag {
            return;
        }
        let (host, viewer, screenful) = (cx.host(), self.viewer(), self.screenful());
        let Some(room) = &mut self.room else { return };
        let channel = room.id.clone();
        room.filter = tag.map(|tag| {
            let asked = tag.clone();
            let page = move |after| {
                let (host, asked) = (host.clone(), asked.clone());
                queries::tagged(
                    host,
                    asked,
                    channel.clone(),
                    viewer.clone(),
                    after,
                    screenful,
                )
            };
            let by_seq = |row: &MsgRow| row.seq;
            let pages = Paged::newest_first(page, by_seq, Chat::filter_pages, cx)
                .on_moved(Chat::filter_moved);
            Filter {
                tag,
                pages,
                stamp: crate::stamped::fresh_stamp(),
            }
        });
        cx.notify();
    }

    pub(crate) fn settle_filter(&mut self, cx: &mut Context<Self>) {
        let Some(tag) = self.filtered().map(|filter| filter.tag.clone()) else {
            return;
        };
        if self.room_filters().contains(&tag) {
            return;
        }
        if let Some(room) = &mut self.room {
            room.filter = None;
        }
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
            conversations::view::messages_written(
                heard.talk_keys(),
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
