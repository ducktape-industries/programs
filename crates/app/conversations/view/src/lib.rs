//! Conversations: one conversation of any program's place, opened by its conversations link, with
//! its messages, threads below them and composer, in a pane of its own or framed by the view whose
//! place it is (`read.rs` and `conversations_contract::frame` say what the two hand each other).

#[macro_use(as_is, say)]
extern crate view as _;

mod accessories;
mod account_drafts;
mod account_reads;
mod actions;
mod at_the_end;
mod attach;
mod away;
mod bursts;
mod cards;
mod compose;
mod composer;
mod copy_picture;
mod custom;
mod delivery;
mod drafts;
mod editing;
mod emoji;
mod fences;
mod find;
mod folds;
mod forming;
mod handed;
mod handover;
mod heard;
mod hosted;
mod in_place;
mod kept;
mod kept_drafts;
mod latest;
mod linked;
mod linking;
mod links;
mod links_shown;
mod listing;
mod markup;
mod message;
mod named;
mod names;
mod offers;
mod origins;
mod place;
mod policies;
mod post_debug;
mod pressed_on;
mod previews;
mod program_schema;
mod programs;
mod proof;
mod proposals;
mod queries;
mod questions;
mod quoting;
mod read;
mod reporting;
mod reports;
mod room;
mod saved;
mod saved_page;
mod sealed;
mod sealed_heard;
mod seals;
mod session;
mod shortcuts;
mod shown;
mod sight;
mod snippets;
mod spoken;
mod stands;
mod standstill;
mod state;
mod statuses;
mod story;
mod swipe;
mod tagged;
mod threads;
mod threads_open;
mod titles;
mod trust;
mod typing;
mod ui;
mod voice;
mod watch;
mod web_pages;
mod words;
mod working;
mod worn;

pub use state::*;

use view::prelude::*;

impl View for Conversation {
    const NAME: &'static str = crate::sentences::conversations.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/messages-square.svg";
    const TINT: Tint = Tint::Blue;
    const DOORLESS: bool = true;
    const SHORTCUTS: &'static [view::Shortcut] = shortcuts::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        // the heads' time: which day "Today" is
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Live,
        Capability::Lane,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        Capability::Notify,
        Capability::Store,
        // a file object, read for the chunks Download hands the host
        Capability::Blob,
        Capability::File,
        Capability::Key,
        Capability::Sound,
        Capability::Text,
        Capability::Microphone,
        Capability::Recording,
        // a round of the game a room shows while its network is away
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    /// Follows the host and reads what the screen shows: on a first mount,
    /// and again after a snapshot, whose in-flight work it parks.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // in hand from the first tick: a room read before any frame is sized by it
        self.layout.rem = window.rem_size().into();
        self.lays(window.ladder());

        self.hold_files(cx);
        self.hold_trust(cx);
        self.hold_working(cx);
        self.hold_linked(cx);
        self.fences = fence_view::Fences::new(cx);
        self.follow_accounts(cx);
        self.follow_records(cx);
        self.drafts.follow(cx);
        if let Some(room) = &self.room {
            room.threads.follow(cx);
        }
        for mut draft in self.drafts.values_mut() {
            draft.adopt_in_flight();
        }
        self.menu = None;
        self.copy = None;
        self.watch(cx);
        self.follow_seats(cx);
        self.project(cx);
        self.follow_held(cx);
        self.check_deliveries(cx);
        self.learn_hosted(cx);
        self.begin_reads(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Conversation {
    // What follows from the conversation as a whole, brought up to it once it moved: the drawing
    // after it only reads. A pass notifies when it moved something, and is then run again.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.rem = window.rem_size().into();
        if !std::mem::replace(&mut self.is_taken_over, true) {
            self.take_over(cx);
        }
        if self.menu.is_some() {
            let whole = window.viewport_size();
            self.layout.window = (whole.width.into(), whole.height.into());
        }
        self.find_fresh();
        self.retire_indexed(cx);
        self.seat_drafts(cx);
        self.settle_shown_edit(cx);
        self.settle_kept_drafts(cx);
        self.settle_handed_in(cx);
        self.settle_keyboard(window, cx);
        self.settle_gates(cx);
        self.settle_away(cx);
        let comments = self.commented_item(window.touch());
        let links = self.links_shown_for(comments.as_ref().map(|item| item.program.as_str()));
        self.settle_places_linked(&links, cx);
        self.settle_quotes(&links, cx);
        self.follow_working(cx);
        self.follow_post_facts(cx);
        self.settle_story(cx);
        self.settle_place_names(&links, cx);
        self.settle_previews(links, cx);
        self.settle_title(cx);
        self.settle_words(cx);
        self.settle_delete(cx);
        self.settle_reads(cx);
        self.settle_followed(cx);
        self.enter_rows(cx);
        self.settle_sealed(cx);
        self.settle_proof(cx);
        self.settle_filter(cx);
        self.settle_reports(window.touch(), cx);
        self.settle_saved_page(cx);
        self.settle_reporting(window, cx);
        self.settle_accessories(cx);
        self.settle_named(cx);
        self.settle_files(cx);
        self.settle_deliveries(cx);
        self.settle_proposals(cx);
        self.settle_opening();
        self.settle_policies(cx);
        self.settle_busy(cx);
        self.settle_flat_replies(cx);
        self.settle_questions(cx);
        self.settle_typing(cx);
        self.settle_picture_up();
        self.settle_lifted(window.touch(), cx);
        self.settle_selecting(cx);
        self.settle_card(cx);
        self.lay_panes(cx);
        self.settle_first_post(cx);
        self.settle_rows(cx);
    }
}

impl Render for Conversation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.lays(window.ladder());
        // the one pick: a phone draws the Expo app's own screens, every
        // other window the desktop's (STRUCTURE v2)
        let (screen, back) = match (self.reports.opened, window.touch()) {
            _ if self.is_a_card_on_its_way() => (ui::placeholders::card().into_any_element(), None),
            _ if self.is_yet_to_float() => (div().into_any_element(), None),
            _ if self.saved_page.opened => ui::saved::render(self, cx),
            (true, touch) => ui::reports::render(self, touch, cx),
            (false, true) => ui::phone::render(self, cx),
            (false, false) => (ui::render(self, cx).into_any_element(), None),
        };
        self.in_its_frame(screen, back)
    }
}

export_view!(Conversation);
view::export_notifier!(account_reads::AccountReads);

#[cfg(test)]
mod tests;

view::sentences!();
