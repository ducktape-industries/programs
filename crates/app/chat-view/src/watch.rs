//! What chat follows while it is open: the session, routes opened into it, whether it is on
//! screen, the read positions another pane keeps, and the live heads of chat, conversations,
//! identity, ownership and the workspace.
use chat_contract::PageRequest;
use program::Reads;
use view::prelude::*;

use crate::{Chat, heard::Heard, links};

impl Chat {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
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
        let rooms = ::chat_contract::ask::Rooms {
            reader: None,
            page: PageRequest::every(),
            heads: true,
        };
        let member_counts = ::chat_contract::ask::MemberCounts {
            channel_ids: Vec::new(),
        };
        let peer = ::chat_contract::ask::Peer {
            channel_id: String::new(),
        };
        let deliveries = ::chat_contract::ask::Deliveries {
            channel_id: String::new(),
            message_ids: Vec::new(),
        };
        let of_chat: &[&dyn Reads] = &[&rooms, &member_counts, &peer, &deliveries];
        cx.follow_reads::<::chat_contract::Contract>(of_chat, |chat, change, cx| match change {
            Ok(change) => chat.changed(Heard::Chat(change.as_ref()), cx),
            Err(refusal) => cx.log_refused("chat's live heads", &refusal),
        })
        .detach();
        let of_workspace: &[&dyn Reads] = &[&crate::filed::top_level(None)];
        cx.follow_reads::<hierarchy_contract::Contract>(of_workspace, |chat, change, cx| {
            match change {
                Ok(change) => chat.workspace_changed(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("the workspace's changes", &refusal),
            }
        })
        .detach();
        let renamed = conversations_contract::ask::Renamed {
            page: PageRequest::every(),
        };
        let of_talk: &[&dyn Reads] = &[
            &rooms,
            &renamed,
            &conversations_contract::tables::LISTENING,
            &conversations_contract::tables::NOTICES,
            &conversations_contract::tables::POSTED_IN,
            &conversations_contract::tables::ROOM_EPOCHS,
            &conversations_contract::tables::GROUPS,
            &conversations_contract::tables::WRAPS,
            &conversations_contract::tables::COMMITS,
            &conversations_contract::tables::KEY_PACKAGES,
        ];
        cx.follow_reads::<::conversations_contract::Contract>(of_talk, |chat, change, cx| {
            match change {
                Ok(change) => chat.changed(Heard::Talk(change.as_ref()), cx),
                Err(refusal) => cx.log_refused("conversations' live heads", &refusal),
            }
        })
        .detach();
        cx.follow::<HostRoute>((), |chat, route, cx| match route {
            Ok(route) => {
                if let Some(opened) = links::opened(&route) {
                    chat.framed = opened.framed;
                    chat.routed = Some((opened.place.clone(), opened.seq));
                    chat.follow_route(opened.place, opened.seq, cx);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        view::Visits::follow(
            cx,
            |chat| &mut chat.visits,
            |chat, place, cx| chat.return_to(place, cx),
        );
        cx.follow_framing(|chat, framing, cx| match framing {
            Ok(framing) => {
                let inline = view::Given::of(&framing.given).inline;
                if chat.inline != inline {
                    chat.inline = inline;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("what the embed hands", &refusal),
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await.unwrap_or_default();
            let opens_panes = hosted.has(<view::methods::LinkPane as view::methods::Method>::KIND);
            let names_items =
                hosted.has(<view::methods::WatchItemAsks as view::methods::Method>::KIND);
            let _ = this.update(cx, |chat, cx| {
                chat.opens_panes = opens_panes;
                chat.read_methods(&hosted, cx);
                if names_items {
                    chat.follow_item_asks(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.follow::<ChainHeads>((), |chat, head, cx| match head {
            Ok(head) => chat.widgets_ticked(head.time, cx),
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
        let of_identity: &[&dyn Reads] = &[
            &accounts,
            &narrowed,
            &identity_contract::tables::ACCOUNT_MLS_KEYS,
            &identity_contract::tables::DEPARTED,
            &identity_contract::tables::DEVICE_GROUP_CHAINS,
            &identity_contract::tables::DEVICE_GROUP_GENERATIONS,
            &identity_contract::tables::DEVICE_OFFERS,
        ];
        cx.follow_reads::<identity_contract::Contract>(
            of_identity,
            |chat, change, cx| match change {
                Ok(change) => chat.identity_moved(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("identity's live heads", &refusal),
            },
        )
        .detach();
        policy_view::item::follow(cx, |chat, head, cx| match head {
            Ok(change) => chat.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
    }
}

impl Chat {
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
