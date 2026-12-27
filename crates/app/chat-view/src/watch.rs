//! What chat follows of its host while it is open: the session, routes opened into it, whether it
//! is on screen and the read positions another pane keeps. What programs answer is followed where
//! it is held.
use view::prelude::*;

use crate::{Chat, links};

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
                chat.notice = says!(
                    format!("Couldn’t read the session: {}", design::sentence(&refusal)),
                    format!("세션을 읽지 못했습니다: {}", design::sentence(&refusal))
                );
                cx.notify();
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
                if chat.inline != inline || !chat.framing_heard {
                    chat.inline = inline;
                    chat.framing_heard = true;
                    cx.notify();
                }
            }
            Err(refusal) => {
                cx.log_refused("what the embed hands", &refusal);
                chat.framing_heard = true;
                cx.notify();
            }
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await.unwrap_or_default();
            let opens_panes = hosted.opens_beside();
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
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<HostVisible>((), |chat, visible, cx| match visible {
            Ok(visible) => chat.visibility_changed(visible, cx),
            Err(refusal) => cx.log_refused("visibility", &refusal),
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
