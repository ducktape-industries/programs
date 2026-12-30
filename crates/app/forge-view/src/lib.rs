//! Forge: repositories, code, commits, refs and the Changes a reviewer lives in, on the view
//! `View` shape. The forge program answers everything this screen shows, in borsh, through one
//! method (`program.query`); conversation is chat's, through the method chat-view uses.
//
// Reads are a cache keyed by the query itself: `sync` asks what the current screen needs,
// issues what is missing, and drops what the reader has navigated away from. An event changes the
// state in `navigate` and `actions`; what follows from the state as a whole is brought up to it in
// `settle_all`, before the draw; a draw only reads.
//
// - `state`: what the view holds; `select`: what the screens read out of it.
// - `sync`: which reads the screen needs; `queries`: how one read is asked.
// - `navigate`, `actions`, `review`, `tree`: what an event changes.
// - `editor`: one entity a repository, with its open files and edits; `commit`, `resolve`: what it
//   sends and looks up.
// - `words`: every sentence both designs say; `markdown`: where a document's links go; `blob`:
//   the open file's lines, text and blocks, read once for either design (the SDK's `markdown`
//   crate parses and draws them); `card`: a change, or one message of it, in a link's card; `labels`: the labels of the bare duck:// links a document
//   draws; `sources`: the texts the host colours a line per row; `moments`: the days forge says by
//   their blocks;
//   `line`: the merge line the open change waits in; `list`: a list as one Tab stop.
// - `ui`: the desktop's screens; `ui::phone`: the phone's (the Expo app's).
//
// What becomes a notice is attribution's, in forge's words (`crates/app/forge/src/told.rs`);
// `notifier.rs` tells the sidebar which change an address is, open panes or none.

#[macro_use(as_is, say)]
extern crate view as _;

mod notifier;
mod policies;
pub use notifier::ForgeItems;
view::export_notifier!(ForgeItems);

mod amend;
mod api;
mod blob;
mod card;
mod ci;
mod commit;
mod drafts;
mod editor;
mod labels;
mod landing;
mod line;
mod list;
mod markdown;
mod moments;
mod queries;
mod resolve;
mod schemas;
mod select;
mod sources;
mod stands;
mod state;
mod sync;
mod tree;
mod turned;
mod unseen;
mod via;
mod words;

mod actions;
mod navigate;
mod review;
mod ui;

use view::accounts::Found;
use view::methods::WatchKey;
use view::prelude::*;

pub(crate) use select::Stage;
pub use state::Forge;

impl View for Forge {
    const NAME: &'static str = crate::sentences::forge.english();
    const ORDER: Option<u32> = Some(6);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/hammer.svg";
    const TINT: Tint = Tint::Orange;
    const TAKES: &'static [&'static str] = &["ducktape-industries/forge/change"];
    const SHORTCUTS: &'static [view::Shortcut] = editor::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        // each card's picture (`blob.get`)
        Capability::Blob,
        Capability::Chain,
        Capability::Code,
        Capability::Store,
        Capability::Text,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(640.);

    /// Every stream this view follows, on a first mount and after a
    /// snapshot. A refused route says so until the reader goes on, a refused
    /// session for as long as none is read.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.touch = window.touch();
        self.fences = fence_view::Fences::new(cx);
        cx.follow_seat(self, files_trait::NAME, |forge| &mut forge.files, |_, _| {});
        cx.follow_publisher(self, |forge| &mut forge.published);
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |forge| &mut forge.talks,
            |_, _| {},
        );
        cx.follow::<WatchKey>((), |forge, key, cx| match key {
            Ok(key) => {
                forge.key = Some(key);
                cx.notify();
            }
            Err(refused) => cx.log_refused("this device's key", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |forge, item, cx| match item {
            Ok(session) => forge.session_changed(session, cx),
            Err(refusal) => {
                forge.session_unread = Some(design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
        cx.follow::<HostRoute>((), |forge, route, cx| match route {
            Ok(route) => {
                forge.visits.routed();
                forge.named = navigate::message_of(&route);
                match forge.stands_in(&route) {
                    true => cx.notify(),
                    false => forge.open_route(&route, cx),
                }
                forge.land_on_what_is_named();
            }
            Err(refusal) => {
                forge.on_page.lost_link = words::unfollowed(&refusal);
                cx.notify();
            }
        })
        .detach();
        self.hear_what_frames_it(cx);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |forge| &mut forge.visits,
            |forge, place, cx| forge.return_to(place, cx),
        );
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = navigate::item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        view::unsent::Records::follow(cx);
        self.people = Found::who_answer();
        self.follow_accounts(cx);
        self.follow_editors(cx);
        self.follow_links(cx);
        self.follow_code(cx);
        self.follow_moments(cx);
        self.sync(cx);
        cx.observe_self(Self::settle_all).detach();
    }
}

impl Render for Forge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.framing_heard {
            return div().id("forge-unframed").w_full().into_any_element();
        }
        if let Some(message) = self.message_card() {
            return message.into_any_element();
        }
        if let Some(change) = self.change_card(window, cx) {
            return change;
        }
        let ladder = window.ladder();
        match window.touch() {
            true => ui::phone::render(self, &ladder, cx),
            false => ui::render(self, &ladder, cx).into_any_element(),
        }
    }
}

pub(crate) fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}

impl Forge {
    /// Brings what follows from the state up to it, once after what changed it and before the draw.
    fn settle_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.touch != window.touch() {
            self.touch = window.touch();
            self.sync(cx);
        }
        self.settle_page(cx);
        self.settle_landing(cx);
        self.settle_choices(window);
        self.follow_the_turn(window);
        self.settle_the_reply_whose_line_is_read(cx);
        self.follow_the_reply();
        self.drop_answered_records();
        self.settle_whole_lists();
        self.settle_people(cx);
        cx.set_title(self.title());
        self.settle_showing(cx);
        self.settle_card(cx);
    }

    fn title(&self) -> String {
        match (&self.nav.repo, self.nav.change) {
            (None, _) => say!(repositories).to_owned(),
            (Some(repo), None) => repo.clone(),
            (Some(repo), Some(n)) => match self.change() {
                Some((change, ..)) => forge_contract::change_title(repo, n, &change.title),
                None => format!("{repo} · #{n}"),
            },
        }
    }

    fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.shown_route();
        let depth = self.nav.depth();
        let left = self.settled.replace((showing.clone(), depth));
        let leaves_the_page = left.is_none_or(|(route, under)| route != showing || under < depth);
        let is_a_step = std::mem::take(&mut self.stepped) && leaves_the_page;
        if !is_a_step {
            self.visits.replaces();
        }
        self.visits.settle(self.where_it_stands(), cx);
        cx.set_showing(showing);
    }

    fn where_it_stands(&self) -> view::Stands {
        view::Stands::page(self.nav.depth(), self.page_name()).on(self.place())
    }
}

export_view!(Forge);

#[cfg(test)]
mod tests;

view::sentences!();
