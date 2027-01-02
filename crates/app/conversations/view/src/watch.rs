//! What the view follows of its host while it is open: the session, routes opened into it, what
//! its frame hands it, the chain's heads and whether it is on screen. Every follower says what a
//! refusal means to it; none ends on one.
use view::prelude::*;

use crate::{Conversation, links};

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
                chat.session_unread = Some(design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        self.follow_frame(cx);
        cx.follow::<HostRoute>((), |chat, route, cx| match route {
            Ok(route) => {
                let opens_the_pane = !chat.knows_its_place;
                chat.nowhere = None;
                chat.learns_its_place(cx);
                chat.leave_reporting(cx);
                if let Some(picked) = crate::reports::routed(&route) {
                    chat.open_reports(picked, cx);
                } else if let Some(account) = crate::reporting::routed(&route) {
                    chat.begin_reporting(account, cx);
                } else if crate::saved_page::routed(&route) {
                    chat.open_saved_page(cx);
                } else if let Some((place, seq)) = links::route_target(&route) {
                    chat.reports = Default::default();
                    chat.saved_page = Default::default();
                    let thread = links::route_thread(&route);
                    if opens_the_pane && chat.stands_where_it_is_opened(&place, seq, thread) {
                        chat.routed = Some((place, seq));
                        return;
                    }
                    chat.routed_to(place, seq, thread, cx);
                } else if !route.is_empty() {
                    chat.nowhere = Some(route);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await;
            let _ = this.update(cx, |chat, cx| {
                // Asked after the route, whose first item is the link that mounted the view.
                chat.learns_its_place(cx);
                let Some(hosted) = hosted else {
                    return;
                };
                let names_items =
                    hosted.has(<view::methods::WatchItemAsks as view::methods::Method>::KIND);
                let is_felt = hosted.has(<view::methods::HostFelt as view::methods::Method>::KIND);
                chat.opens_panes = hosted.opens_beside();
                let says_it_is_away =
                    hosted.has(<view::methods::HostNetworkAway as view::methods::Method>::KIND);
                if says_it_is_away {
                    chat.follow_the_network(cx);
                }
                if names_items {
                    chat.follow_item_asks(cx);
                }
                chat.hears_pulls(is_felt);
                if is_felt {
                    chat.follow_murmurs(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.follow::<ChainHeads>((), |chat, head, cx| match head {
            Ok(head) => {
                cx.time_is(head.time);
                chat.retry_unreached(cx);
                chat.drafts_ticked(head.height, cx);
                if chat.due.is_some_and(|until| head.height > until) {
                    chat.due = None;
                    chat.check_deliveries(cx);
                }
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
    }
}

impl Conversation {
    fn learns_its_place(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.knows_its_place, true) {
            cx.notify();
        }
    }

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
    if crate::reports::routed(route).is_some() {
        return conversations_contract::link::REPORTS.to_owned();
    }
    links::route_target(route).map_or_else(|| route.to_owned(), |(room, _)| room)
}

#[cfg(test)]
mod tests;
