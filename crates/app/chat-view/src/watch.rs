//! What chat follows while it is open: the session, routes opened into it, whether it is on
//! screen, the read positions another pane keeps, and the live heads of chat, conversations,
//! harness, identity and ownership.
//! Every follower says what a refusal means to it; none ends on one.
use view::prelude::*;

use crate::{Chat, heard::Heard, links};

impl Chat {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostDebug>((), |chat, item, cx| {
            let enabled = item.unwrap_or(false);
            if chat.post_debug.enabled != enabled {
                chat.post_debug.enabled = enabled;
                cx.notify();
            }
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
        cx.follow::<Changes<::chat::Chat>>((), |chat, change, cx| match change {
            Ok(change) => chat.changed(Heard::chat(change.as_ref()), cx),
            Err(refusal) => cx.log_refused("chat's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<::conversations::Conversations>>((), |chat, change, cx| match change {
            Ok(change) => chat.changed(Heard::talk(change.as_ref()), cx),
            Err(refusal) => cx.log_refused("conversations' live heads", &refusal),
        })
        .detach();
        cx.follow::<view::methods::StoreChanges>((), |chat, key, cx| match key {
            Ok(key) if key == crate::read::seen_key(&chat.session.signer) => chat.load_seen(cx),
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the store's changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<harness::Harness>>((), |chat, change, cx| match change {
            Ok(change) => {
                chat.facts_heard(change.as_ref(), cx);
                chat.working_heard(change.as_ref(), cx);
            }
            Err(refusal) => cx.log_refused("harness's live heads", &refusal),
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
        cx.follow::<view::methods::FrameGiven>((), |chat, framed, cx| match framed {
            Ok(framed) => {
                let inline = view::Given::of(&framed.given).inline;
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
                chat.widgets_ticked(head.time, cx);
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
        cx.follow::<Changes<identity::Identity>>((), |chat, change, cx| match change {
            Ok(change) => chat.identity_moved(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<ownership::Ownership>>((), |chat, head, cx| match head {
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
