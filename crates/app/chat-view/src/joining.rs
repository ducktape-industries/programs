//! Joining: the reader's seat in each room, known only for the rooms chat's Seated answered, and
//! Browse channels' rooms and their member counts.
use crate::ChannelInfo;
use chat::Op;
use std::collections::BTreeSet;
use view::prelude::*;

use crate::Chat;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Seats {
    asked: BTreeSet<String>,
    held: BTreeSet<String>,
}

impl Seats {
    pub(crate) fn answered(asked: Vec<String>, held: Vec<String>) -> Self {
        Seats {
            asked: asked.into_iter().collect(),
            held: held.into_iter().collect(),
        }
    }

    fn of(&self, channel_id: &str) -> Option<bool> {
        let answered = self.asked.contains(channel_id);
        answered.then(|| self.held.contains(channel_id))
    }
}

pub(crate) struct Browsed<'a> {
    pub(crate) info: &'a ChannelInfo,
    pub(crate) joined: bool,
    pub(crate) count: Option<u64>,
}

fn browsable(info: &ChannelInfo) -> bool {
    !chat::is_direct(&info.channel.id) && !info.channel.archived && !info.channel.members_only()
}

impl Chat {
    pub(crate) fn seat(&self, channel_id: &str) -> Option<bool> {
        self.seated.ready()?.of(channel_id)
    }

    fn sits_in(&self, channel_id: &str) -> bool {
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
            !chat::is_direct(&info.channel.id) && self.sits_in(&info.channel.id)
        })
    }

    pub(crate) fn join(&mut self, channel_id: String, joined: bool, cx: &mut Context<Self>) {
        let unready = channel_id.is_empty() || !self.holds_account();
        if unready {
            return;
        }
        self.submit(Op::Join { channel_id, joined }, cx);
    }

    pub(crate) fn join_room(&mut self, joined: bool, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        self.join(channel_id, joined, cx);
    }

    pub(crate) fn begin_browse(&mut self, cx: &mut Context<Self>) {
        self.browse.get_or_insert_default();
        self.load_member_counts(cx);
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
                joined: self.sits_in(&info.channel.id),
                count: browse.counts.get(&info.channel.id).copied(),
            })
            .collect();
        rows.sort_by_cached_key(|row| row.info.channel.name.to_lowercase());
        rows
    }

    pub(crate) fn load_member_counts(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = (self.channels.ready().into_iter().flatten())
            .filter(|info| browsable(info))
            .map(|info| info.channel.id.clone())
            .collect();
        let unasked = self.browse.is_none() || ids.is_empty();
        if unasked {
            return;
        }
        let read = crate::queries::member_counts(cx.host(), ids.clone());
        cx.land(read, move |chat, read, cx| match read {
            Ok(counts) => {
                if let Some(browse) = &mut chat.browse {
                    browse.counts = ids.into_iter().zip(counts).collect();
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("how many joined each channel", &refusal),
        })
        .detach();
    }
}
