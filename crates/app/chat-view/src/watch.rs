//! What chat follows while it is open: the session, routes opened into it, whether it is on
//! screen, the read positions another pane keeps, and the live heads of chat, harness, identity
//! and ownership.
//! Every follower says what a refusal means to it; none ends on one.
use view::prelude::*;

use crate::{Chat, links};
use identity::Identity;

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
        cx.follow::<HostSession>((), |chat, props, cx| match props {
            Ok(next) => chat.session_changed(next, cx),
            Err(refusal) => {
                chat.notice = format!("Couldn’t read the session: {}", design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        cx.follow::<Changes<::chat::Chat>>((), |chat, change, cx| match change {
            Ok(change) => chat.changed(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("chat's live heads", &refusal),
        })
        .detach();
        cx.follow::<view::methods::StoreChanges>((), |chat, key, cx| match key {
            Ok(key) if key == crate::read::key(&chat.session.signer) => chat.merge_reads(cx),
            Ok(key) if key == crate::read::seen_key(&chat.session.signer) => chat.load_seen(cx),
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the store's changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<harness::Harness>>((), |chat, change, cx| {
            if !chat.origins.facts.stands() {
                chat.read_post_facts(cx);
            }
            match change {
                Ok(_)
                    if chat.room.as_ref().is_some_and(|room| {
                        !room.activity.stands()
                            || room.thread.is_some() && !room.thread_activity.stands()
                    }) =>
                {
                    chat.read_activity(cx);
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("harness's live heads", &refusal),
            }
        })
        .detach();
        cx.follow::<HostRoute>((), |chat, route, cx| match route {
            Ok(route) => {
                if let Some(at) = crate::exit::At::of_route(&route) {
                    chat.open_exit(at, cx);
                    cx.notify();
                } else if let Some((channel, seq)) = links::route_target(&route) {
                    chat.search_clear();
                    chat.open_at(channel, seq, cx);
                    cx.notify();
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
            let answers_hosted =
                hosted.has(<view::methods::NotifyAnswered as view::methods::Method>::KIND);
            let opens_panes = hosted.has(<view::methods::LinkPane as view::methods::Method>::KIND);
            let names_items =
                hosted.has(<view::methods::WatchItemAsks as view::methods::Method>::KIND);
            let _ = this.update(cx, |chat, cx| {
                chat.opens_panes = opens_panes;
                if answers_hosted {
                    chat.follow_answers(cx);
                }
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
                chat.exit_head(cx);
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
        cx.follow::<Changes<Identity>>((), |chat, head, cx| match head {
            Ok(_) => {
                chat.load_names(cx);
                chat.load_avatars(cx);
            }
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<ownership::Ownership>>((), |chat, head, cx| match head {
            Ok(change) => chat.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
    }

    fn follow_answers(&mut self, cx: &mut Context<Self>) {
        cx.follow::<view::methods::NotifyAnswered>((), |chat, answered, cx| match answered {
            Ok(answered) => {
                if let Some(reply) = crate::answered::reply(&answered) {
                    chat.post_in_thread(reply.room, reply.root, reply.body, cx);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("answers on notices", &refusal),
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
    match crate::exit::At::of_route(route) {
        Some(_) => route.to_owned(),
        None => links::route_target(route).map_or_else(|| route.to_owned(), |(room, _)| room),
    }
}

#[cfg(test)]
mod tests;
