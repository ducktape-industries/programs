//! Pages: the program's pages, edited block by block, with history, versions and conversations.
//! The page shown is its words (`doc.rs`, sent by `unsent.rs`) and all else of it (`open_page.rs`);
//! `settle` brings what follows from them up to date, and a drawing only reads.

#[macro_use(say)]
extern crate view as _;

mod aloud;
mod block;
mod blocks;
mod byline;
mod calls;
mod card;
mod columns;
mod discussion;
mod doc;
mod edit;
#[cfg(test)]
mod fence_tests;
mod filed;
mod find;
mod focus;
mod fresh;
mod frozen;
mod hand;
mod history;
mod in_place;
mod inline;
mod keys;
mod language_names;
mod languages;
mod linking;
mod lists;
mod more;
mod offer;
mod open_page;
mod outside;
mod page;
mod page_lines;
mod pictures;
mod pieces;
mod places;
mod pointer;
mod present;
mod records;
mod removed;
mod replay;
mod rows;
mod search;
mod sections;
mod sight;
mod slides;
mod splices;
mod store;
mod sub_page;
mod sync;
mod talk_line;
mod todos;
mod tree;
mod ui;
mod undo;
mod unsent;
mod visited;
mod words;
mod working;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::TextField;
use view::accounts::{self, Accounts};
use view::design::Ladder;
use view::prelude::*;

use crate::doc::Doc;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Pages>;

/// What a drawing takes with it, measured as it begins: the look, whether the pane is narrower than
/// any at the default text size, whether the margins have room for the faces of who wrote, changed and
/// commented on a block, and whether what just happened may play its light and words.
#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub(crate) theme: Theme,
    pub(crate) ladder: Ladder,
    pub(crate) margins_hold_faces: bool,
    pub(crate) tells: bool,
}

/// What the side of a wide pane shows beside the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    None,
    /// The page's runs and versions.
    History,
    /// The page's conversation, or one block's, as chat-view draws it.
    Discussion,
}

/// The menu open on a block: blocks after `/`, pages after `[[`, people after `@`, or what a press
/// of + or Turn into opened, with no sign in the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuKind {
    Blocks,
    Pages,
    People,
    TurnInto,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Menu {
    pub(crate) row: u64,
    pub(crate) kind: MenuKind,
    pub(crate) from: usize,
    pub(crate) highlight: mention_view::Highlight,
}

impl Menu {
    fn sign(&self) -> Option<&'static str> {
        match self.kind {
            MenuKind::Blocks => Some("/"),
            MenuKind::Pages => Some("[["),
            MenuKind::People => Some("@"),
            MenuKind::TurnInto => None,
        }
    }

    pub(crate) fn searches(&self) -> bool {
        self.sign().is_some()
    }

    pub(crate) fn search<'a>(&self, text: &'a str, caret: usize) -> Option<&'a str> {
        let after_its_sign = text.get(self.from..caret)?.strip_prefix(self.sign()?)?;
        Some(after_its_sign).filter(|search| !search.starts_with(char::is_whitespace))
    }

    pub(crate) fn sign_and_search(&self, text: &str, caret: usize) -> Range<usize> {
        let from = self.from.min(text.len());
        let end = self.search(text, caret).map_or(from, |_| caret);
        from..end
    }
}

#[derive(Serialize, Deserialize)]
pub struct Pages {
    pub(crate) kept: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(default)]
    pub(crate) visit: view::VisitNumber,
    #[serde(skip)]
    pub(crate) visited: BTreeMap<u64, visited::Visited>,
    #[serde(skip)]
    pub(crate) chain: String,
    #[serde(skip)]
    pub(crate) me: Option<u64>,
    #[serde(skip)]
    pub(crate) key: Option<view::methods::KeyState>,
    #[serde(skip)]
    pub(crate) whose: view::Whose,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) people: accounts::Found,
    #[serde(skip)]
    pub(crate) places: places::Places,
    #[serde(skip)]
    pub(crate) page_rows: BTreeMap<pages_contract::PageId, unsent::PageRow>,
    #[serde(skip)]
    pub(crate) search: TextField,
    #[serde(skip)]
    pub(crate) hits: search::Search,
    #[serde(skip)]
    pub(crate) linkable: search::Linkable,
    // the page open, and those left with something unsent: what is unsent goes on in the next instance
    #[serde(default, with = "unsent::kept_open")]
    pub(crate) doc: Option<Doc>,
    #[serde(default, with = "unsent::kept_left")]
    pub(crate) left: unsent::Left,
    #[serde(skip)]
    pub(crate) uploads: pictures::Uploads,
    #[serde(default)]
    pub(crate) unmade: sub_page::Unmade,
    #[serde(skip)]
    pub(crate) open_page: open_page::OpenPage,
    #[serde(skip)]
    pub(crate) outside: outside::Outside,
    #[serde(skip)]
    pub(crate) calls: call_view::Calls,
    #[serde(skip)]
    pub(crate) opening: Option<open_page::Opening>,
    #[serde(skip)]
    pub(crate) making: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) was_opened_to_make_a_page: bool,
    #[serde(skip)]
    pub(crate) just_made: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) freezes: BTreeMap<pages_contract::PageId, history::Freezing>,
    #[serde(skip)]
    pub(crate) removals: BTreeMap<pages_contract::PageId, Task<()>>,
    #[serde(skip)]
    pub(crate) removed: removed::Removed,
    #[serde(skip)]
    pub(crate) jobs_sent: BTreeMap<pages_contract::PageId, &'static str>,
    #[serde(skip)]
    pub(crate) renames: Reread<Rc<view::renamed::Renames>>,
    /// The program that keeps the network's files, for the links to them.
    #[serde(default)]
    pub(crate) files: view::Seat,
    /// The one that keeps its conversations, and the one that runs its agents, for theirs.
    #[serde(default)]
    pub(crate) talks: view::Seat,
    #[serde(default)]
    pub(crate) agents: view::Seat,
    #[serde(skip)]
    pub(crate) is_on_screen: bool,
    #[serde(skip)]
    pub(crate) slots: view::unsent::Slots,
    #[serde(skip)]
    pub(crate) outbox: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
    /// The pages no node answered for as they were read on, and what asks again once one may.
    #[serde(skip)]
    pub(crate) unanswered: BTreeSet<unsent::Key>,
    #[serde(skip)]
    pub(crate) asks_again: Option<Task<()>>,
    #[serde(default)]
    pub(crate) languages: BTreeMap<pages_contract::PageId, String>,
    #[serde(default)]
    pub(crate) wide: bool,
    #[serde(default)]
    pub(crate) unfolded: BTreeSet<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) tree_pick: Option<tree::Pick>,
    #[serde(skip)]
    pub(crate) unfolding: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) carrying: view::design::Carrying<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) moved: Vec<filed::Moved>,
    #[serde(skip)]
    pub(crate) side: Side,
    #[serde(default)]
    pub(crate) side_w: f32,
    #[serde(default)]
    pub(crate) comments_h: Option<f32>,
    #[serde(default)]
    pub(crate) presses_to_write: u64,
    /// Whether a link's card frames it, cut off at the card's edge.
    #[serde(skip)]
    pub(crate) in_a_card: bool,
    #[serde(skip)]
    pub(crate) framing_heard: bool,
    #[serde(skip)]
    pub(crate) card: card::Card,
    /// Where the newest link opened into it points: the host hands a link out once, so it is kept for the
    /// code that takes this view over.
    #[serde(default)]
    pub(crate) routed: Option<edit::Target>,
    #[serde(skip)]
    pub(crate) note: Option<String>,
    #[serde(skip)]
    pub(crate) says_unsaved: Option<unsent::Key>,
    #[serde(skip)]
    pub(crate) aloud: aloud::Aloud,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
    #[serde(skip)]
    pub(crate) embeds: BTreeMap<(pages_contract::PageId, u64), bool>,
    #[serde(skip)]
    pub(crate) in_place: in_place::InPlace,
    #[serde(skip)]
    pub(crate) toggles: BTreeMap<pages_contract::PageId, doc::Unfolded>,
    #[serde(skip)]
    pub(crate) fences: fence_view::Fences,
    #[serde(skip)]
    pub(crate) host_draws_found: bool,
    #[serde(skip)]
    pub(crate) host_frames_hear: bool,
    #[serde(skip)]
    pub(crate) host_takes_in: bool,
    #[serde(skip)]
    pub(crate) host_gives_up_tab: bool,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            kept: None,
            visits: Default::default(),
            visit: Default::default(),
            visited: BTreeMap::new(),
            chain: String::new(),
            me: None,
            key: None,
            whose: Default::default(),
            accounts: Default::default(),
            people: accounts::Found::who_answer(),
            places: Default::default(),
            page_rows: BTreeMap::new(),
            search: TextField::default(),
            hits: Default::default(),
            linkable: Default::default(),
            doc: None,
            left: BTreeMap::new(),
            uploads: Default::default(),
            unmade: BTreeSet::new(),
            open_page: Default::default(),
            outside: Default::default(),
            calls: Default::default(),
            opening: None,
            making: None,
            was_opened_to_make_a_page: false,
            just_made: None,
            freezes: BTreeMap::new(),
            removals: BTreeMap::new(),
            removed: Default::default(),
            jobs_sent: BTreeMap::new(),
            renames: Default::default(),
            files: Default::default(),
            talks: Default::default(),
            agents: Default::default(),
            is_on_screen: false,
            slots: Default::default(),
            outbox: None,
            heads: None,
            unanswered: BTreeSet::new(),
            asks_again: None,
            languages: BTreeMap::new(),
            wide: false,
            unfolded: BTreeSet::new(),
            tree_pick: None,
            unfolding: None,
            carrying: view::design::Carrying::default(),
            moved: Vec::new(),
            side: Side::None,
            side_w: 0.,
            comments_h: None,
            presses_to_write: 0,
            in_a_card: false,
            framing_heard: false,
            card: Default::default(),
            routed: None,
            note: None,
            says_unsaved: None,
            aloud: Default::default(),
            labels: view::labels::Labels::default(),
            embeds: BTreeMap::new(),
            in_place: Default::default(),
            toggles: BTreeMap::new(),
            fences: Default::default(),
            host_draws_found: false,
            host_frames_hear: false,
            host_takes_in: false,
            host_gives_up_tab: false,
        }
    }
}

impl View for Pages {
    const NAME: &'static str = crate::sentences::pages.english();
    const ORDER: Option<u32> = Some(4);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/file-text.svg";
    const TINT: Tint = Tint::Amber;
    const CREATES: &'static [&'static str] = &[crate::sentences::page.english()];
    const SHORTCUTS: &'static [view::Shortcut] = keys::SHORTCUTS;
    const TAKES: &'static [&'static str] = &["ducktape-industries/pages/page"];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Op,
        Capability::Clipboard,
        Capability::File,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
        Capability::Text,
        Capability::Live,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(360.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.fences = fence_view::Fences::new(cx);
        self.follow_accounts(cx);
        self.watch(cx);
        self.hear_what_frames_it(cx);
        self.follow_seats(cx);
        let hosted = cx.host().hosted();
        cx.spawn(async move |view, cx| {
            let Some(hosted) = hosted.await else { return };
            let _ = view.update(cx, |view, cx| {
                view.host_draws_found = hosted.draws_found_marks();
                view.host_frames_hear = hosted.frames_hear();
                view.host_takes_in = hosted.takes_in();
                view.host_gives_up_tab = hosted.gives_up_tab();
                cx.notify();
            });
        })
        .detach();
        match (&self.doc, self.kept) {
            (Some(_), _) => self.stands(cx),
            (None, Some(page)) => self.visit(page, None, cx),
            (None, None) => self.stand_pages(cx),
        }
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
        cx.observe_self(|view, _, _| view.look_over()).detach();
        view::unsent::Slots::follow(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Pages {
    fn follow_seats(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.talks,
            |_, _| {},
        );
        cx.follow_seat(self, agents_trait::NAME, |view| &mut view.agents, |_, _| {});
        cx.follow_seat(
            self,
            files_trait::NAME,
            |view| &mut view.files,
            Self::settle_pictures,
        );
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_language(window, cx);
        let original = self.doc.as_mut().and_then(Doc::take_moved);
        let moved = match self.open_page.language.paper() {
            Some(paper) => paper.take_moved(),
            None => original,
        };
        if let Some(moved) = &moved {
            self.settle_headings(moved);
            self.find_again(moved);
            self.settle_pictures(cx);
        }
        self.settle_uploads(cx);
        self.lay_lines(cx);
        self.settle_card(cx);
        self.settle_fresh();
        self.settle_history(cx);
        self.settle_bylines();
        self.settle_showing(cx);
        self.settle_side(cx);
        self.settle_menu(cx);
        self.settle_access(cx);
        self.settle_jump(cx);
        self.settle_days(cx);
        self.follow_heads(cx);
        self.settle_outside(cx);
        self.settle_calls(cx);
        self.settle_gist(cx);
        self.settle_offer(cx);
        self.settle_fields(window);
        let link = self.link_at_caret();
        if moved.is_some() | (link != self.open_page.link_under) {
            self.open_page.link_under = link;
            self.settle_labels(cx);
        }
        self.settle_here(cx);
        self.settle_opening(cx);
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        if let Some(card) = self.in_its_card(ladder, cx) {
            return card;
        }
        match ladder.touch {
            true => ui::phone::render(self, ladder, cx),
            false => ui::render(self, ladder, cx),
        }
    }
}

pub use lists::PagesLists;
view::export_notifier!(PagesLists);

export_view!(Pages);

view::sentences!();
