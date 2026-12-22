//! What the view follows while it is open: the session, routes opened into it, what its frame
//! hands it, whether it is on screen, the chain's heads, the open room's rows and the names
//! conversations, identity and ownership keep.
//! Every follower says what a refusal means to it; none ends on one.
use view::prelude::*;

use crate::{Conversation, heard::Heard, links};
use conversations_contract::Contract as Conversations;
use conversations_contract::tables::{
    ACCESS, EMOJIS, GROUPS, HEADS, MESSAGES, NAMES, NAMING, REACTIONS, REPLIES, ROOM_EPOCHS, ROOTS,
    SAVED_AT, SWITCHES,
};
use identity_contract::Contract as Identity;
use program::Reads;

impl Conversation {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostDebug>((), |chat, item, cx| {
            chat.set_debug(item.unwrap_or(false), cx);
        })
        .detach();
        cx.follow::<view::methods::WatchKey>((), |chat, key, cx| match key {
            Ok(key) => chat.key_changed(key, cx),
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow::<HostSession>((), |chat, props, cx| match props {
            Ok(next) => chat.session_changed(next, cx),
            Err(refusal) => {
                chat.notice = format!("Couldn’t read the session: {}", design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        cx.follow_reads::<Conversations>(&[&EMOJIS, &NAMES], |chat, change, cx| match change {
            Ok(change) => chat.names_written(Heard::of(change.as_ref()), cx),
            Err(refusal) => cx.log_refused("conversations' names and emoji", &refusal),
        })
        .detach();
        self.follow_frame(cx);
        cx.follow::<HostRoute>((), |chat, route, cx| match route {
            Ok(route) => {
                if let Some((place, seq)) = links::route_target(&route) {
                    chat.routed_to(place, seq, links::route_thread(&route), cx);
                }
            }
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let Some(hosted) = hosted.await else {
                return;
            };
            let opens_panes = hosted.has(<view::methods::LinkPane as view::methods::Method>::KIND);
            let names_items =
                hosted.has(<view::methods::WatchItemAsks as view::methods::Method>::KIND);
            let _ = this.update(cx, |chat, cx| {
                chat.opens_panes = opens_panes;
                if names_items {
                    chat.follow_item_asks(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.follow::<ChainHeads>((), |chat, head, cx| match head {
            Ok(head) => {
                chat.deliveries_ticked(head.height, cx);
                chat.linked_ticked(head.time, cx);
                let today = Some(crate::message::day_of(head.time));
                if chat.today != today {
                    chat.today = today;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<HostVisible>((), |chat, visible, cx| match visible {
            Ok(visible) => chat.visibility_changed(visible, cx),
            Err(refusal) => cx.log_refused("visibility", &refusal),
        })
        .detach();
        let accounts = identity_contract::ask::List {
            page: identity_contract::PageRequest::every(),
        };
        let narrowed = identity_contract::ask::Narrowed {
            page: identity_contract::PageRequest::every(),
        };
        cx.follow_reads::<Identity>(&[&accounts, &narrowed], |chat, change, cx| match change {
            Ok(change) => chat.identity_moved(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        policy_view::item::follow(cx, |chat, head, cx| match head {
            Ok(change) => chat.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
    }

    /// The open room's own rows, and no other room's: each table of conversations is keyed by the
    /// room first, under the name its program had when the room was first written.
    pub(crate) fn follow_room(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            self.room_feed = None;
            return;
        };
        let named = crate::place::address(&room.id);
        let kept = self.stored.address(&named);
        let mut rows = Vec::new();
        for key in [kept.root_key(), kept.resource.key()] {
            rows.extend([
                ACCESS.under(&key),
                GROUPS.under(&key),
                HEADS.under(&key),
                MESSAGES.under(&key),
                REACTIONS.under(&key),
                REPLIES.under(&key),
                ROOM_EPOCHS.under(&key),
                ROOTS.under(&key),
            ]);
        }
        for program in [named.resource.program, kept.resource.program.clone()] {
            rows.extend([NAMING.under(&program), SWITCHES.under(&program)]);
        }
        let saved = (self.my_account()).map(|me| SAVED_AT.under(&(me, kept.resource.key())));
        rows.extend(saved);
        let reads: Vec<&dyn Reads> = rows.iter().map(|under| under as &dyn Reads).collect();
        let feed = cx.follow_reads::<Conversations>(&reads, |chat, change, cx| match change {
            Ok(change) => chat.changed(Heard::of(change.as_ref()), cx),
            Err(refusal) => cx.log_refused("the room's live heads", &refusal),
        });
        self.room_feed = Some(feed);
    }

    fn names_written(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        if heard.touches(&EMOJIS) {
            self.load_emojis(cx);
        }
        if heard.touches(&NAMES) {
            self.load_stored(cx);
        }
    }
}

impl Conversation {
    fn follow_item_asks(&mut self, cx: &mut Context<Self>) {
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refusal) => cx.log_refused("the host's item asks", &refusal),
        })
        .detach();
    }
}

pub(crate) fn item_of(route: &str) -> String {
    links::route_target(route).map_or_else(|| route.to_owned(), |(room, _)| room)
}

#[cfg(test)]
mod tests;
