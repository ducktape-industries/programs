//! Joining: the reader's seat in each room, as chat answers it with the room, and Browse channels'
//! rooms and their member counts.
use crate::ChannelInfo;
use chat_contract::Op;
use view::prelude::*;

use crate::{Chat, words};

pub(crate) struct Browsed<'a> {
    pub(crate) info: &'a ChannelInfo,
    pub(crate) joined: bool,
    pub(crate) count: Option<u64>,
}

fn browsable(info: &ChannelInfo) -> bool {
    !chat_contract::is_direct(&info.channel.id)
        && !info.channel.archived
        && !info.channel.members_only()
}

impl Chat {
    pub(crate) fn seat(&self, channel_id: &str) -> Option<bool> {
        self.me()?;
        Some(self.info(channel_id)?.seated)
    }

    pub(crate) fn sits_in(&self, channel_id: &str) -> bool {
        self.seat(channel_id) == Some(true)
    }

    pub(crate) fn reading_unjoined(&self) -> bool {
        let Some(info) = self.room_info() else {
            return false;
        };
        let unseated = self.seat(&info.channel.id) == Some(false);
        self.holds_account() && browsable(info) && unseated
    }

    pub(crate) fn joined_here(&self) -> bool {
        self.room_info().is_some_and(|info| {
            !chat_contract::is_direct(&info.channel.id) && self.sits_in(&info.channel.id)
        })
    }

    pub(crate) fn join(&mut self, channel_id: String, joined: bool, cx: &mut Context<Self>) {
        let unready = channel_id.is_empty() || !self.holds_account();
        if unready | self.waits_for_its_seat(&channel_id) {
            return;
        }
        self.seats_asked.insert(channel_id.clone(), joined);
        let done = words::has_joined(&self.room_name(&channel_id), joined);
        let asked = channel_id.clone();
        let refused = move |chat: &mut Self, _: &mut Context<Self>| {
            chat.seats_asked.remove(&asked);
        };
        self.submit_or(Op::Join { channel_id, joined }, done, refused, cx);
    }

    /// Whether the reader asked to join or to leave this room and its seat has yet to say so.
    pub(crate) fn waits_for_its_seat(&self, channel_id: &str) -> bool {
        self.seats_asked.contains_key(channel_id)
    }

    pub(crate) fn settle_seats_asked(&mut self) {
        let mut asked = std::mem::take(&mut self.seats_asked);
        asked.retain(|room, joined| self.seat(room) == Some(!*joined));
        self.seats_asked = asked;
    }

    pub(crate) fn join_room(&mut self, joined: bool, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        self.join(channel_id, joined, cx);
    }

    pub(crate) fn begin_browse(&mut self, cx: &mut Context<Self>) {
        self.browse.get_or_insert_default();
        cx.notify();
    }

    /// Browse in place of a room there was nothing in.
    pub(crate) fn browse_instead(&mut self, cx: &mut Context<Self>) {
        self.close_room();
        self.begin_browse(cx);
    }

    pub(crate) fn browsed(&self) -> Vec<Browsed<'_>> {
        let Some(browse) = &self.browse else {
            return Vec::new();
        };
        let query = browse.query.text().trim().to_lowercase();
        let mut rows: Vec<Browsed<'_>> = (self.channels.ready().into_iter().flatten())
            .filter(|info| browsable(info))
            .filter(|info| query.is_empty() || info.channel.name.to_lowercase().contains(&query))
            .map(|info| Browsed {
                info,
                joined: self.holds_account() & info.seated,
                count: (browse.counts.ready())
                    .and_then(|counts| counts.get(&info.channel.id).copied()),
            })
            .collect();
        rows.sort_by_cached_key(|row| row.info.channel.name.to_lowercase());
        rows
    }

    pub(crate) fn settle_member_counts(&mut self, cx: &mut Context<Self>) {
        if self.browse.is_none() {
            return;
        }
        let ids: Vec<String> = (self.channels.ready().into_iter().flatten())
            .filter(|info| browsable(info))
            .map(|info| info.channel.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        let asked = chat_contract::ask::MemberCounts {
            channel_ids: ids.clone(),
        };
        cx.stand(
            self,
            |chat| &mut chat.browse.get_or_insert_default().counts,
            asked,
            move |counts| ids.iter().cloned().zip(counts).collect(),
            |chat, cx| {
                let counts = chat.browse.as_ref().map(|browse| &browse.counts);
                if let Some(refusal) = counts.and_then(|counts| counts.failed()) {
                    cx.log_refused("how many joined each channel", refusal);
                }
            },
        );
    }
}
