//! Chat: channels, direct messages and search. A room's messages are conversations-view's, drawn in
//! an embed (`frame.rs`); chat keeps the room list, the room's chrome and its facts: seats, seals,
//! reads, rules, widgets and notices (`notifier.rs`, run by the host once per network).
mod actions;
mod channel_meta;
mod choices;
mod delivered;
mod filed;
mod filters;
mod folds;
mod frame;
mod history;
mod huddles;
mod inbox;
mod joining;
mod kept;
mod links;
mod listed;
mod member;
mod names;
mod notices;
mod notifier;
mod place;
mod policies;
mod posting;
mod queries;
mod read;
mod room;
mod room_list;
mod room_menu;
mod rooms;
mod rules;
mod sealing;
mod search;
mod session;
mod settings;
mod settle;
mod state;
mod threads_open;
mod titles;
mod ui;
mod unsaved;
mod watch;
mod widget;
mod words;

pub use listed::ChannelInfo;
pub use notifier::ChatNotices;
view::export_notifier!(ChatNotices);

pub use state::*;

use view::prelude::*;

impl View for Chat {
    const NAME: &'static str = words::CHAT;
    const ORDER: Option<u32> = Some(1);
    const DESCRIPTION: &'static str =
        "Channels, direct messages, threads, search and the live call of this workspace.";
    const ICON: &'static str = "icons/messages-square.svg";
    const TINT: Tint = Tint::Blue;
    const CREATES: &'static [&'static str] = &[words::CHAT];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Live,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        Capability::Notify,
        Capability::Store,
        Capability::Blob,
        Capability::File,
        Capability::Key,
        Capability::Sound,
        Capability::Text,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(560.);
    const WINDOW_WIDTH: Option<view::Rems> = Some(view::design::rem(1200.));
    const TAKES: &'static [&'static str] = &["ducktape-industries/chat/room"];

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_touch(window);
        view::unsent::Records::follow(cx);
        self.room_menu = None;
        self.watch(cx);
        self.follow_huddle(cx);
        cx.follow::<view::methods::WatchCreateAsks>((), |chat, ask, cx| match ask {
            Ok(ask) => chat.create_asked(ask, cx),
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's create asks", &refused),
        })
        .detach();
        self.seat_inbox(window, cx);
        self.faces = view::faces::Faces::new(cx);
        self.seed_names(cx);
        self.begin_reads(cx);
        if let Some(room) = &self.room {
            let (id, thread) = (room.id.clone(), room.thread);
            let landing = room.thread_landing_untaken;
            self.open(id.clone(), cx);
            if let Some(root) = thread {
                self.open_thread_beside(id, root, landing, cx);
            }
        }
        let unanswered = !self.search.query.is_empty() && self.search.hits.is_idle();
        if unanswered {
            self.search_now(cx);
        }
        self.settle(settle::Moved::ALL, cx);
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.take_touch(window) {
            self.settle(settle::Moved::TOUCH, cx);
        }
        self.frames_stand();
        self.settle_unsaved(cx);
        if window.touch() {
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx).into_any_element()
        }
    }
}

impl Chat {
    fn take_touch(&mut self, window: &Window) -> bool {
        let touch = window.touch();
        std::mem::replace(&mut self.layout.touch, touch) != touch
    }
}

export_view!(Chat);

#[cfg(test)]
mod tests;
