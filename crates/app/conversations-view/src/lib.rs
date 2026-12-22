//! Conversations: one conversation of any program's place, opened by its conversations link, with
//! its messages, threads below them and composer, in a pane of its own or framed by the view whose
//! place it is (`read.rs` and `conversations_contract::frame` say what the two hand each other).
mod accessories;
mod actions;
mod attach;
mod bursts;
mod cards;
mod compose;
mod composer;
mod copy_picture;
mod custom;
mod delivery;
mod emoji;
mod find;
mod folds;
mod heard;
mod hosted;
mod kept;
mod linked;
mod links;
mod listing;
mod markup;
mod message;
mod named;
mod names;
mod notes;
mod origins;
mod peek;
mod place;
mod policies;
mod post_debug;
mod previews;
mod program_schema;
mod proposals;
mod queries;
mod questions;
mod quoting;
mod read;
mod room;
mod saved;
mod sealed;
mod session;
mod shortcuts;
mod sight;
mod snippets;
mod specs;
mod stamped;
mod state;
mod tagged;
mod threads_open;
mod titles;
mod typing;
mod ui;
mod watch;
mod words;
mod working;

pub use state::*;

use view::prelude::*;

impl View for Conversation {
    const NAME: &'static str = "Conversations";
    const DESCRIPTION: &'static str = "One conversation of a page, a block, a change or a room: its messages, threads and composer.";
    const ICON: &'static str = "icons/messages-square.svg";
    const TINT: Tint = Tint::Blue;
    const DOORLESS: bool = true;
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

    /// Follows the host and reads what the screen shows: on a first mount,
    /// and again after a snapshot, whose in-flight work it parks.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // in hand from the first tick: a room read before any frame is sized by it
        self.take_viewport(window);

        for draft in self.drafts.values_mut() {
            draft.adopt_in_flight();
        }
        self.menu = None;
        self.copy = None;
        self.watch(cx);
        cx.follow_running(
            self,
            ::chat_contract::PROGRAM,
            |view| &mut view.chat,
            |_, _| {},
        );
        self.project(cx);
        self.follow_held(cx);
        self.check_deliveries(cx);
        self.learn_hosted(cx);
        self.faces.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        self.seed_names(cx);
        self.begin_reads(cx);
        self.follow_room(cx);
        if let Some(room) = &self.room {
            let id = room.id.clone();
            let threads: Vec<u64> = room.threads.keys().copied().collect();
            self.read_room_gates(cx);
            match self.alone() {
                Some(_) => self.read_saved(cx),
                None => self.open(id, cx),
            }
            for root in threads {
                self.reply_in_thread(root, cx);
            }
        }
    }
}

impl Render for Conversation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the panes clamp to it before the frame that shows them
        self.take_viewport(window);
        self.find_fresh();
        self.retire_indexed();
        self.seat_drafts(cx);
        self.settle_keyboard(window);
        self.settle_quotes(cx);
        self.settle_previews(cx);
        self.settle_place_names(cx);
        self.stand_post_facts(cx);
        // names land async: the frame is the one place that sees each
        self.settle_title(cx);
        self.settle_reads(cx);
        self.settle_rows(cx);
        self.settle_sealed(cx);
        self.settle_filter(cx);
        self.settle_notes(cx);
        self.settle_accessories(cx);
        self.settle_named(cx);
        self.settle_files(cx);
        self.settle_proposals(cx);
        self.settle_opening();
        self.settle_policies(cx);
        self.settle_busy(cx);
        self.settle_flat_replies(cx);
        self.settle_questions(cx);
        self.settle_typing(cx);
        // the one pick: a phone draws the Expo app's own screens, every
        // other window the desktop's (STRUCTURE v2)
        let screen = if window.touch() {
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx).into_any_element()
        };
        self.in_its_frame(screen)
    }
}

impl Conversation {
    // The pane's size, as the host lays the frame out.
    fn take_viewport(&mut self, window: &Window) {
        let size = window.viewport_size();
        self.layout.viewport = (size.width.into(), size.height.into());
        self.layout.rem = window.rem_size().into();
    }
}

export_view!(Conversation);

#[cfg(test)]
mod tests;
