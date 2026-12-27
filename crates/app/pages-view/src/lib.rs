//! Pages: the program's pages, edited block by block, with history, versions and conversations.
//! The page shown is its words (`doc.rs`, sent by `unsent.rs`) and all else of it (`open_page.rs`);
//! `settle` brings what follows from them up to date, and a drawing only reads.
mod aloud;
mod block;
mod blocks;
mod byline;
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
mod inline;
mod keys;
mod linking;
mod lists;
mod more;
mod offer;
mod open_page;
mod page;
mod page_lines;
mod pictures;
mod pieces;
mod places;
mod pointer;
mod present;
mod records;
mod replay;
mod search;
mod sections;
mod sight;
mod slides;
mod splices;
mod store;
mod sub_page;
mod sync;
mod todos;
mod tree;
mod ui;
mod undo;
mod unsent;
mod visited;
mod words;
mod working;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::TextField;
use view::accounts::{self, Accounts};
use view::design::Ladder;
use view::design::wanted::Wanted;
use view::prelude::*;

use crate::doc::Doc;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Pages>;

/// What a drawing takes with it, measured as it begins: the look, whether the pane is narrower than
/// any at the default text size, the lane beside the words where it has room for one, and whether
/// what just happened may play its light and words.
#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub(crate) theme: Theme,
    pub(crate) ladder: Ladder,
    pub(crate) lane: Option<Lane>,
    pub(crate) tells: bool,
}

/// How wide the lane beside the words is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    /// As the margin it stands in, so each row is laid out anew as the pane's edge is dragged.
    Margin,
    /// As a side, where the margin has room for one: a row keeps its size there and only moves.
    Side,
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

/// The menu a block opened: blocks after `/`, pages after `[[`, people after `@`, or Turn into.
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
    pub(crate) whose: view::Whose,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) people: accounts::Found,
    #[serde(skip)]
    pub(crate) places: places::Places,
    #[serde(skip)]
    pub(crate) page_rows: BTreeMap<pages_contract::PageId, view::Standing>,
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
    pub(crate) opening: Option<open_page::Opening>,
    #[serde(skip)]
    pub(crate) making: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) just_made: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) freezes: BTreeMap<pages_contract::PageId, history::Freezing>,
    #[serde(skip)]
    pub(crate) removals: BTreeMap<pages_contract::PageId, Task<()>>,
    #[serde(skip)]
    pub(crate) jobs_sent: BTreeMap<pages_contract::PageId, &'static str>,
    #[serde(skip)]
    pub(crate) stored: Reread<Rc<conversations_contract::view::Stored>>,
    #[serde(skip)]
    pub(crate) is_on_screen: bool,
    #[serde(skip)]
    pub(crate) another_room: Wanted<bool>,
    #[serde(skip)]
    pub(crate) hears_another_room: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) slots: view::unsent::Slots,
    #[serde(skip)]
    pub(crate) outbox: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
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
    /// Whether a link's card frames it, cut off at the card's edge.
    #[serde(skip)]
    pub(crate) in_a_card: bool,
    #[serde(skip)]
    pub(crate) note: Option<String>,
    #[serde(skip)]
    pub(crate) aloud: aloud::Aloud,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
    #[serde(skip)]
    pub(crate) embeds: BTreeMap<(pages_contract::PageId, u64), bool>,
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
            opening: None,
            making: None,
            just_made: None,
            freezes: BTreeMap::new(),
            removals: BTreeMap::new(),
            jobs_sent: BTreeMap::new(),
            stored: Default::default(),
            is_on_screen: false,
            another_room: Default::default(),
            hears_another_room: None,
            slots: Default::default(),
            outbox: None,
            heads: None,
            wide: false,
            unfolded: BTreeSet::new(),
            tree_pick: None,
            unfolding: None,
            carrying: view::design::Carrying::default(),
            moved: Vec::new(),
            side: Side::None,
            side_w: 0.,
            comments_h: None,
            in_a_card: false,
            note: None,
            aloud: Default::default(),
            labels: view::labels::Labels::default(),
            embeds: BTreeMap::new(),
            toggles: BTreeMap::new(),
            fences: Default::default(),
            host_draws_found: false,
            host_frames_hear: false,
            host_takes_in: false,
            host_gives_up_tab: false,
        }
    }
}

pub(crate) const PAGE: &str = "Page";

impl View for Pages {
    const NAME: &'static str = words::NAME;
    const ORDER: Option<u32> = Some(4);
    const DESCRIPTION: &'static str = "The network's pages, edited together block by block, with their history, versions and comments.";
    const ICON: &'static str = "icons/file-text.svg";
    const TINT: Tint = Tint::Amber;
    const CREATES: &'static [&'static str] = &[PAGE];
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
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(360.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.fences = fence_view::Fences::new(cx);
        self.follow_accounts(cx);
        self.watch(cx);
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.in_a_card = view::Given::of(&framing.given).inline;
                cx.notify();
            }
            Err(refused) => cx.log_refused("what the embed hands", &refused),
        })
        .detach();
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
        let forgets = cx.heed(&self.another_room, |view, _, cx| view.settle_fresh(cx));
        self.hears_another_room = Some(forgets);
        cx.observe_self(|view, _, _| view.look_over()).detach();
        view::unsent::Slots::follow(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Pages {
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(moved) = self.doc.as_mut().and_then(Doc::take_moved) {
            self.settle_headings(&moved);
            self.find_again(&moved);
            self.settle_pictures(cx);
            self.settle_labels(cx);
        }
        self.settle_uploads(cx);
        self.lay_lines(cx);
        self.settle_fresh(cx);
        self.settle_history(cx);
        self.settle_bylines();
        self.settle_showing(cx);
        self.settle_side(cx);
        self.settle_menu(cx);
        self.settle_access(cx);
        self.settle_offer(cx);
        let asks = std::mem::take(&mut self.open_page.pending);
        let in_hand = self.open_page.focus.row();
        if let Some(doc) = &mut self.doc {
            for (block, command) in asks {
                match doc.draws_a_field_of(block, in_hand) {
                    true => window.dispatch(command),
                    false => doc.answers_no_more(block),
                }
            }
        }
        if let Some(row) = self.open_page.pending_focus.take() {
            self.focus_row(row, window);
        }
        self.settle_here(cx);
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        match ladder.touch {
            true => ui::phone::render(self, ladder, cx),
            false => ui::render(self, ladder, cx),
        }
    }
}

pub use lists::PagesLists;
view::export_notifier!(PagesLists);

export_view!(Pages);
