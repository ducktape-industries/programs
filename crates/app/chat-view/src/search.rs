//! Search: the rooms whose names hold it, from the rooms the view holds; and messages, a screenful
//! a page, by `#tag` or by every word, Show more reading the page after.
use std::collections::BTreeSet;

use crate::ChannelInfo;
use conversations_contract::MsgRow;
use view::prelude::*;

use crate::queries::search_hits;
use crate::{Chat, Hits, Search};

fn screenful(cx: &App) -> usize {
    let row = design::height::ROW as f32;
    cx.measure(move |size| (f32::from(size.height) / row).ceil() as usize + 1)
}

impl Chat {
    pub(crate) fn search_submit(&mut self, cx: &mut Context<Self>) {
        let query = self.search.draft.text().trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.search.query = query;
        self.search_now(cx);
    }

    pub(crate) fn search_now(&mut self, cx: &mut Context<Self>) {
        let (text, viewer) = (self.search.query.clone(), self.viewer());
        let host = cx.host();
        let screenful = screenful(cx);
        (self.search.paging, self.search.refused) = (None, None);
        // the bar drawn over the hits while this read runs goes even when it answers the same
        cx.load_then(
            self,
            async move {
                let (rows, next_after) =
                    search_hits(host, text, None, viewer, None, screenful).await?;
                Ok(Hits {
                    rows,
                    has_more: next_after.is_some(),
                    next_after,
                })
            },
            |chat| &mut chat.search.hits,
            |chat, cx| {
                chat.read_hit_titles(cx);
                cx.notify();
            },
        );
    }

    // A search held with no hits, one taken up from the view's state or asked as another reader.
    pub(crate) fn settle_search(&mut self, cx: &mut Context<Self>) {
        let unanswered = !self.search.query.is_empty() && self.search.hits.is_idle();
        if unanswered {
            self.search_now(cx);
        }
    }

    pub(crate) fn search_more(&mut self, cx: &mut Context<Self>) {
        let Loadable::Ready(hits) = &self.search.hits else {
            return;
        };
        let Some(after) = hits.next_after.clone() else {
            return;
        };
        if self.search.paging.is_some() {
            return;
        }
        let (text, viewer) = (self.search.query.clone(), self.viewer());
        let screenful = screenful(cx);
        let more = search_hits(cx.host(), text, None, viewer, Some(after), screenful);
        self.search.refused = None;
        cx.notify();
        self.search.paging = Some(cx.land(more, |chat, result, cx| {
            cx.notify();
            chat.search.paging = None;
            let (rows, next_after) = match result {
                Ok(page) => page,
                Err(refusal) => {
                    chat.search.refused = Some(refusal);
                    return;
                }
            };
            if let Some(hits) = chat.search.hits.ready_mut() {
                for row in rows {
                    let key = (crate::place::of(&row), row.seq);
                    if !hits
                        .rows
                        .iter()
                        .any(|h| (crate::place::of(h), h.seq) == key)
                    {
                        hits.rows.push(row);
                    }
                }
                hits.has_more = next_after.is_some();
                hits.next_after = next_after;
            }
            chat.read_hit_titles(cx);
        }));
    }

    fn read_hit_titles(&mut self, cx: &mut Context<Self>) {
        let hits = self.search.hits.ready().into_iter();
        let places: BTreeSet<String> = hits
            .flat_map(|hits| hits.rows.iter().map(crate::place::of))
            .collect();
        for place in places {
            self.read_place_title(&place, cx);
        }
    }

    /// What a hit says, with each account it mentions by name.
    pub(crate) fn hit_words(&self, row: &MsgRow) -> String {
        let said = conversations_contract::document::one_line(&row.blocks, self.names());
        match said.is_empty() {
            true => row.text.clone(),
            false => said,
        }
    }

    // The rooms whose names hold what was searched (a leading `#` aside), in the program's order:
    // how a room the lists leave out is found. Archived and direct rooms never are.
    pub(crate) fn found_rooms(&self) -> Vec<&ChannelInfo> {
        let query = self.search.query.trim();
        let query = query
            .strip_prefix('#')
            .unwrap_or(query)
            .trim()
            .to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let rooms = self.channels.ready().into_iter().flatten();
        view::keyed(rooms, |info| info.channel.id.clone())
            .map(|(_, info)| info)
            .filter(|info| !info.channel.archived && !chat_contract::is_direct(&info.channel.id))
            .filter(|info| info.channel.name.to_lowercase().contains(&query))
            .collect()
    }

    // A found room opened from the desktop's results: the search let go, as a hit's is.
    pub(crate) fn open_found(&mut self, channel_id: String, cx: &mut Context<Self>) {
        self.search_clear();
        self.create = None;
        self.choose(channel_id, cx);
    }

    pub(crate) fn search_clear(&mut self) {
        self.search = Search::default();
    }

    pub(crate) fn search_empty(&mut self) {
        self.search = Search {
            shown: self.search.shown,
            ..Search::default()
        };
    }

    pub(crate) fn open_hit(&mut self, place: String, seq: u64, cx: &mut Context<Self>) {
        self.search_clear();
        self.create = None;
        self.open_at(place, seq, cx);
    }
}
