//! Chat: channels, direct messages, threads and search.
//!
//! The view's state is one struct per pane (`state.rs`). Rows come from the
//! `chat` program through its own types (`queries.rs`), are folded with the
//! name directory into what a frame draws (`message.rs`, `names.rs`) at
//! render time, and `render` (`ui/`) never mutates: what an event changes
//! lands in the handlers of `room`, `actions`, `search` and `compose`. The
//! rich editor is the composer (`composer.rs`, `composer/`), over the SDK's
//! text field.
//!
//! What becomes a notice is chat's NOTIFIER's (`notifier.rs`): the host runs
//! it once per network, open panes or none, and a pane posts nothing.
mod actions;
mod armored;
mod attach;
mod bursts;
mod channel_meta;
mod choices;
mod compose;
mod composer;
mod copy_picture;
mod custom;
mod emoji;
mod filters;
mod find;
mod folds;
mod heard;
mod huddles;
mod inbox;
mod joining;
mod kept;
mod links;
mod listed;
mod listing;
mod markup;
mod member;
mod message;
mod names;
mod notices;
mod notifier;
mod origins;
mod peek;
mod place;
mod policies;
mod post_debug;
mod previews;
mod program_schema;
mod proposals;
mod queries;
mod quoting;
mod read;
mod room;
mod room_list;
mod room_menu;
mod rooms;
mod rules;
mod saved;
mod sealing;
mod search;
mod session;
mod settings;
mod settle;
mod shortcuts;
mod snippets;
mod specs;
mod stamped;
mod state;
mod switches;
mod threads_open;
mod titles;
mod trail;
mod typing;
mod ui;
mod watch;
mod widget;
mod words;
mod working;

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
        // the heads' time: which day "Today" is
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Live,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        Capability::Notify,
        Capability::Store,
        // a file object, read for the chunks Save hands the host
        Capability::Blob,
        Capability::File,
        Capability::Key,
        Capability::Sound,
    ];
    // at 480 an agent message's head line is cut at the room's edge
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(560.);
    // the room list, the room and a thread open beside it, none squeezed
    const WINDOW_WIDTH: Option<view::Rems> = Some(view::design::rem(1200.));
    const TAKES: &'static [&'static str] = &["chat/room"];

    /// Follows the host and reads what the screen shows: on a first mount,
    /// and again after a snapshot, whose in-flight work it parks.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // in hand from the first tick: a room read before any frame is sized by it
        self.take_viewport(window);
        // a send in flight when the snapshot was taken never came back:
        // park its body as a failed send the composer can restore
        for draft in self.drafts.values_mut() {
            draft.retire_device_requests();
        }
        self.menu = None;
        self.copy = None;
        self.watch(cx);
        cx.follow::<view::methods::WatchCreateAsks>((), |chat, ask, cx| match ask {
            Ok(ask) => chat.create_asked(ask, cx),
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's create asks", &refused),
        })
        .detach();
        self.seat_inbox(window, cx);
        self.learn_hosted(cx);
        if self.session.connected {
            self.load_kept(cx);
        }
        self.load_names(cx);
        self.load_emojis(cx);
        self.load_stored(cx);
        if self.channels.is_idle() {
            self.load_channels(cx);
        }
        if let Some(room) = &self.room {
            let id = room.id.clone();
            let threads: Vec<u64> = room.threads.keys().copied().collect();
            self.open(id, cx);
            for root in threads {
                self.reply_in_thread(root, cx);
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
        self.find_fresh();
        if self.take_viewport(window) {
            self.settle(settle::Moved::VIEWPORT, cx);
        }
        if window.touch() {
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx).into_any_element()
        }
    }
}

impl Chat {
    // The pane's size, as the host lays the frame out.
    fn take_viewport(&mut self, window: &Window) -> bool {
        let size = window.viewport_size();
        let viewport: (f32, f32) = (size.width.into(), size.height.into());
        let rem: f32 = window.rem_size().into();
        let touch = window.touch();
        let held = (self.layout.viewport, self.layout.rem, self.layout.touch);
        self.layout.viewport = viewport;
        self.layout.rem = rem;
        self.layout.touch = touch;
        held != (viewport, rem, touch)
    }
}

export_view!(Chat);

#[cfg(test)]
mod tests;
