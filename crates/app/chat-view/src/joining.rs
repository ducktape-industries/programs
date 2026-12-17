//! Joining: the reader's seat in the open room, Browse channels' rooms and their member
//! counts, and the ask before a send that mentions an account the room has not seated.
use crate::ChannelInfo;
use chat::{Op, Principal};
use view::prelude::*;

use crate::Chat;

pub(crate) struct Browsed<'a> {
    pub(crate) info: &'a ChannelInfo,
    pub(crate) joined: bool,
    pub(crate) count: Option<u64>,
}

fn browsable(info: &ChannelInfo) -> bool {
    !chat::is_direct(&info.channel.id) && !info.channel.archived && !info.channel.members_only()
}

impl Chat {
    fn sits_in(&self, channel_id: &str) -> bool {
        (self.seated.ready()).is_some_and(|seats| seats.contains(channel_id))
    }

    pub(crate) fn reading_unjoined(&self) -> bool {
        let Some(info) = self.room_info() else {
            return false;
        };
        self.holds_account()
            && self.seated.ready().is_some()
            && browsable(info)
            && !self.sits_in(&info.channel.id)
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

    pub(crate) fn unseated(&self, channel: &str, mentions: &[u64]) -> Vec<Principal> {
        let room = self.room.as_ref().filter(|room| room.id == channel);
        let Some(members) = room.and_then(|room| room.members.ready()) else {
            return Vec::new();
        };
        let private = chat::is_direct(channel) || self.sealer(channel).is_some();
        if private {
            return Vec::new();
        }
        let me = self.me();
        let mut missing: Vec<Principal> = Vec::new();
        for principal in mentions.iter().copied().map(Principal::Account) {
            let seated = members.iter().any(|member| member.principal == principal);
            let is_me = me.as_ref() == Some(&principal);
            let asks = !seated && !is_me && !missing.contains(&principal);
            if asks {
                missing.push(principal);
            }
        }
        missing
    }

    pub(crate) fn answer_invite(&mut self, invite: bool, cx: &mut Context<Self>) {
        let Some(ask) = self.invite_ask.take() else {
            return;
        };
        if invite {
            for principal in ask.missing {
                let channel_id = ask.channel.clone();
                self.submit(
                    Op::SetMembership {
                        channel_id,
                        principal,
                        member: true,
                    },
                    cx,
                );
            }
        }
        crate::frame::answer(cx.host(), ask.ask, Vec::new(), cx);
    }
}
