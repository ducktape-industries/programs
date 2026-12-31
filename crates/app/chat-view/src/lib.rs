//! Chat: channels, direct messages and search. A room's messages are conversations-view's, drawn in
//! an embed (`frame.rs`); chat keeps the room list, the room's chrome and its facts: seats, seals,
//! reads, rules, widgets and notices (`notifier.rs`, run by the host once per network).

#[macro_use(as_is, say)]
extern crate view as _;

mod actions;
mod answers;
mod channel_meta;
mod channels_spoken;
mod choices;
mod choosing;
mod delivered;
mod filed;
mod filters;
mod folds;
mod frame;
mod full_width;
mod heard;
mod history;
mod huddles;
mod inbox;
mod joining;
mod kept;
mod laid;
mod links;
mod listed;
mod member;
mod members;
mod names;
mod newcomer;
mod notices;
mod notifier;
mod offered;
mod place;
mod policies;
mod posting;
mod queries;
mod read;
mod room;
mod room_list;
mod room_menu;
mod rooms;
mod rooms_board;
mod rules;
mod sealing;
mod search;
mod session;
mod settings;
mod settle;
mod state;
mod talk;
mod threads_open;
mod titles;
mod ui;
mod unsaved;
mod waiting;
mod watch;
mod widget;
mod words;

pub use listed::ChannelInfo;
pub use notifier::ChatNotices;
view::export_notifier!(ChatNotices);

pub use state::*;

use view::prelude::*;

impl View for Chat {
    const NAME: &'static str = crate::sentences::chat.english();
    const ORDER: Option<u32> = Some(1);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/messages-square.svg";
    const TINT: Tint = Tint::Blue;
    const CREATES: &'static [&'static str] = &[crate::sentences::chat.english()];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        Capability::Notify,
        Capability::Store,
        Capability::Blob,
        Capability::Key,
        Capability::Text,
        // the keys of the rooms with agents, which another program's code keeps on this device
        Capability::Device,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(ROOM_LEAST_W as f64);
    const WINDOW_WIDTH: Option<view::Rems> = Some(view::design::rem(1200.));
    const TAKES: &'static [&'static str] = &["ducktape-industries/chat/room"];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.fences = fence_view::Fences::new(cx);
        self.follow_accounts(cx);
        view::unsent::Records::follow(cx);
        self.room_menu = None;
        self.watch(cx);
        self.follow_list_drawn(cx);
        self.follow_huddle(cx);
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |chat| &mut chat.talks,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            abi::role::IDENTITY,
            |chat| &mut chat.accounts_kept,
            |_, _| {},
        );
        cx.follow::<view::methods::WatchCreateAsks>((), |chat, ask, cx| match ask {
            Ok(ask) => chat.create_asked(ask, cx),
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's create asks", &refused),
        })
        .detach();
        self.begin_reads(cx);
        if let Some(room) = &self.room {
            let (id, thread) = (room.id.clone(), room.thread);
            let landing = room.thread_landing_untaken;
            self.open(id.clone(), cx);
            if let Some(root) = thread {
                self.open_thread_beside(id, root, landing, Vec::new(), cx);
            }
        }
        let opens_on = self.where_it_stands(cx);
        self.visits = view::Visits::follow(
            cx,
            opens_on,
            |chat| &mut chat.visits,
            |chat, place, cx| chat.return_to(place, cx),
        );
        cx.observe_self(Self::settle).detach();
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.framing_heard {
            div().id("chat-unframed").w_full().into_any_element()
        } else if window.touch() {
            ui::phone::render(self, &window.ladder(), cx)
        } else {
            ui::render(self, &window.ladder(), cx).into_any_element()
        }
    }
}

export_view!(Chat);
view::export_answers!(encryption_role::Answering<answers::RoomKeys>);

#[cfg(test)]
mod tests;

view::sentences!();
