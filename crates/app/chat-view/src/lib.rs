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
//! it once per network, open panes or none, and a pane posts nothing. The
//! `notifier` feature builds it alone, with the modules it reads
//! (`links`, `message`, `names`), in place of the view.
#![cfg_attr(feature = "notifier", allow(dead_code))]
#[cfg(not(feature = "notifier"))]
mod actions;
#[cfg(not(feature = "notifier"))]
mod activity;
#[cfg(not(feature = "notifier"))]
mod armored;
#[cfg(not(feature = "notifier"))]
#[cfg(not(feature = "notifier"))]
mod attach;
#[cfg(not(feature = "notifier"))]
mod bursts;
#[cfg(not(feature = "notifier"))]
mod channel_meta;
#[cfg(not(feature = "notifier"))]
mod compose;
#[cfg(not(feature = "notifier"))]
mod composer;
#[cfg(not(feature = "notifier"))]
mod copy_picture;
#[cfg(not(feature = "notifier"))]
mod custom;
#[cfg(not(feature = "notifier"))]
mod emoji;
#[cfg(not(feature = "notifier"))]
mod filters;
#[cfg(not(feature = "notifier"))]
mod find;
#[cfg(not(feature = "notifier"))]
mod folds;
mod heard;
#[cfg(not(feature = "notifier"))]
mod huddles;
#[cfg(not(feature = "notifier"))]
mod inbox;
#[cfg(not(feature = "notifier"))]
mod joining;
#[cfg(not(feature = "notifier"))]
mod kept;
mod links;
mod listed;
#[cfg(not(feature = "notifier"))]
mod listing;
#[cfg(not(feature = "notifier"))]
mod markup;
mod member;
mod message;
mod names;
#[cfg(not(feature = "notifier"))]
mod notices;
mod notifier;
#[cfg(not(feature = "notifier"))]
mod origins;
#[cfg(not(feature = "notifier"))]
mod peek;
mod place;
#[cfg(not(feature = "notifier"))]
mod policies;
#[cfg(not(feature = "notifier"))]
mod post_debug;
#[cfg(not(feature = "notifier"))]
mod previews;
#[cfg(not(feature = "notifier"))]
mod program_schema;
#[cfg(not(feature = "notifier"))]
mod proposals;
#[cfg(not(feature = "notifier"))]
mod queries;
#[cfg(not(feature = "notifier"))]
mod questions;
#[cfg(not(feature = "notifier"))]
mod quoting;
mod read;
#[cfg(not(feature = "notifier"))]
mod room;
#[cfg(not(feature = "notifier"))]
mod room_list;
#[cfg(not(feature = "notifier"))]
mod room_menu;
mod rooms;
#[cfg(not(feature = "notifier"))]
mod rules;
#[cfg(not(feature = "notifier"))]
mod saved;
#[cfg(not(feature = "notifier"))]
mod sealing;
#[cfg(not(feature = "notifier"))]
mod search;
#[cfg(not(feature = "notifier"))]
mod session;
#[cfg(not(feature = "notifier"))]
mod settings;
#[cfg(not(feature = "notifier"))]
mod shortcuts;
#[cfg(not(feature = "notifier"))]
mod snippets;
#[cfg(not(feature = "notifier"))]
mod specs;
#[cfg(not(feature = "notifier"))]
mod stamped;
#[cfg(not(feature = "notifier"))]
mod state;
#[cfg(not(feature = "notifier"))]
mod switches;
#[cfg(not(feature = "notifier"))]
mod threads_open;
#[cfg(not(feature = "notifier"))]
mod titles;
#[cfg(not(feature = "notifier"))]
mod trail;
#[cfg(not(feature = "notifier"))]
mod typing;
#[cfg(not(feature = "notifier"))]
mod ui;
#[cfg(not(feature = "notifier"))]
mod watch;
#[cfg(not(feature = "notifier"))]
mod widget;
mod words;

pub use listed::ChannelInfo;
pub use notifier::ChatNotices;
#[cfg(feature = "notifier")]
view::export_notifier!(ChatNotices);

#[cfg(not(feature = "notifier"))]
pub use state::*;

#[cfg(not(feature = "notifier"))]
use view::prelude::*;

#[cfg(not(feature = "notifier"))]
impl View for Chat {
    const NAME: &'static str = words::CHAT;
    const ORDER: Option<u32> = Some(1);
    const DESCRIPTION: &'static str =
        "Channels, direct messages, threads, search and the live call of this workspace.";
    const ICON: &'static str = "icons/messages-square.svg";
    const TINT: Tint = Tint::Blue;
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
        self.seat_inbox(window, cx);
        self.learn_hosted(cx);
        if self.session.connected {
            self.load_kept(cx);
        }
        if self.names.is_idle() {
            self.load_names(cx);
        }
        self.load_avatars(cx);
        self.load_emojis(cx);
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
    }
}

#[cfg(not(feature = "notifier"))]
impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the panes clamp to it before the frame that shows them
        self.take_viewport(window);
        self.seat_drafts();
        self.settle_quotes(cx);
        self.settle_previews(cx);
        self.settle_huddles(cx);
        self.stand_post_facts(cx);
        // names land async: the frame is the one place that sees each
        self.settle_title(cx);
        self.settle_opened(cx);
        self.settle_reads(window.touch(), cx);
        self.settle_showing(cx);
        self.settle_dm_heads(cx);
        self.settle_files(cx);
        self.settle_proposals(cx);
        self.settle_opening();
        self.settle_widgets(cx);
        self.settle_rules(cx);
        self.settle_policies(cx);
        self.settle_busy(cx);
        self.settle_switches(cx);
        self.settle_flat_replies(cx);
        self.settle_questions(cx);
        self.settle_inbox(cx);
        self.settle_typing(cx);
        self.load_seated(false, cx);
        // the one pick: a phone draws the Expo app's own screens, every
        // other window the desktop's (STRUCTURE v2)
        // the rooms the reader listens to: both lists hold them, and `#` offers them
        if !self.listening_asked {
            self.load_listening(cx);
        }
        if window.touch() {
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx).into_any_element()
        }
    }
}

#[cfg(not(feature = "notifier"))]
impl Chat {
    // The pane's size, as the host lays the frame out.
    fn take_viewport(&mut self, window: &Window) {
        let size = window.viewport_size();
        self.layout.viewport = (size.width.into(), size.height.into());
        self.layout.rem = window.rem_size().into();
    }
}

#[cfg(not(feature = "notifier"))]
export_view!(Chat);

#[cfg(all(test, not(feature = "notifier")))]
mod tests;
