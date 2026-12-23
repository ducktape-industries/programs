//! Pages: the program's pages, edited block by block, with history, versions and conversations.
//! Model `doc.rs`, sync `sync.rs`/`blocks.rs`, edits on their way `unsent.rs`, the program
//! `page.rs`/`store.rs`, history `history.rs`, discussion `discussion.rs`, tree `tree.rs`.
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
mod history;
mod inline;
mod keys;
mod lists;
mod more;
mod page;
mod page_lines;
mod places;
mod pointer;
mod present;
mod records;
mod search;
mod sections;
mod slides;
mod store;
mod sub_page;
mod sync;
mod todos;
mod tree;
mod ui;
mod unsent;
mod words;
mod working;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use view::TextField;
use view::design::Ladder;
use view::prelude::*;

use crate::doc::Doc;
use crate::edit::Landing;
use crate::history::History;
use crate::inline::Names;
use crate::pointer::{Pointer, Selection};
use crate::store::Found;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Pages>;

#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub(crate) theme: Theme,
    pub(crate) ladder: Ladder,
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
    #[serde(skip)]
    pub(crate) chain: String,
    #[serde(skip)]
    pub(crate) me: Option<u64>,
    #[serde(skip)]
    pub(crate) names: Names,
    #[serde(skip)]
    pub(crate) faces: view::faces::Faces,
    #[serde(skip)]
    pub(crate) roster: conversations_contract::view::Names,
    #[serde(skip)]
    pub(crate) editing: Reread<Vec<pages_contract::Editor>>,
    #[serde(skip)]
    pub(crate) present: present::Present,
    #[serde(skip)]
    pub(crate) places: places::Places,
    // where the workspace files the places' pages, and the order under each unfolded page
    #[serde(skip)]
    pub(crate) filed: Reread<filed::Placings>,
    #[serde(skip)]
    pub(crate) orders: BTreeMap<pages_contract::PageId, Reread<Vec<pages_contract::PageId>>>,
    #[serde(skip)]
    pub(crate) working: view::Reread<Vec<harness_contract::Mark>>,
    #[serde(skip)]
    pub(crate) turns: working_view::Turns,
    #[serde(skip)]
    pub(crate) page_rows: BTreeMap<pages_contract::PageId, view::Standing>,
    #[serde(skip)]
    pub(crate) cursor: Option<view::Standing>,
    #[serde(skip)]
    pub(crate) shared: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) mine: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) search: TextField,
    #[serde(skip)]
    pub(crate) hits: search::Search,
    // the page open, and those left with something unsent: what is unsent goes on in the next instance
    #[serde(default, with = "unsent::kept_open")]
    pub(crate) doc: Option<Doc>,
    #[serde(default, with = "unsent::kept_left")]
    pub(crate) left: unsent::Left,
    #[serde(default)]
    pub(crate) unmade: sub_page::Unmade,
    #[serde(skip)]
    pub(crate) slots: view::unsent::Slots,
    #[serde(skip)]
    pub(crate) outbox: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) reading: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) focus: focus::Focus,
    #[serde(skip)]
    pub(crate) selected: Selection,
    #[serde(skip)]
    pub(crate) pointer: Pointer,
    #[serde(skip)]
    pub(crate) in_hand: Option<u64>,
    #[serde(default)]
    pub(crate) wide: bool,
    pub(crate) removing: bool,
    #[serde(default)]
    pub(crate) unfolded: BTreeSet<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) unfolding: Option<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) carrying: view::design::Carrying<pages_contract::PageId>,
    #[serde(skip)]
    pub(crate) moved: Vec<filed::Moved>,
    #[serde(skip)]
    pub(crate) sizing: Option<columns::Sizing>,
    #[serde(skip)]
    pub(crate) menu: Option<Menu>,
    #[serde(skip)]
    pub(crate) page_menu: Option<more::PageMenu>,
    #[serde(skip)]
    pub(crate) copied: bool,
    #[serde(skip)]
    pub(crate) side: Side,
    #[serde(skip)]
    pub(crate) talk: discussion::Talk,
    #[serde(skip)]
    pub(crate) fresh: fresh::Fresh,
    #[serde(default)]
    pub(crate) side_w: f32,
    #[serde(default)]
    pub(crate) comments_h: Option<f32>,
    #[serde(skip)]
    pub(crate) comments_drawn_h: Option<f32>,
    #[serde(skip)]
    pub(crate) history: History,
    #[serde(skip)]
    pub(crate) landing: Option<Landing>,
    #[serde(skip)]
    pub(crate) reveal: Option<(u64, u64)>,
    #[serde(skip)]
    pub(crate) reveals: u64,
    #[serde(skip)]
    pub(crate) listed: page_lines::Listed,
    #[serde(skip)]
    pub(crate) table_x: BTreeMap<u64, f32>,
    #[serde(skip)]
    pub(crate) contents: sections::Contents,
    #[serde(skip)]
    pub(crate) pictures: std::collections::BTreeMap<String, Loadable<Option<store::Picture>>>,
    #[serde(skip)]
    pub(crate) note: Option<String>,
    #[serde(skip)]
    pub(crate) link_under: Option<(u64, String)>,
    #[serde(skip)]
    pub(crate) pending: Vec<view::wire::WidgetCommand>,
    #[serde(skip)]
    pub(crate) pending_focus: Option<u64>,
    #[serde(skip)]
    pub(crate) struck: BTreeSet<u64>,
    #[serde(skip)]
    pub(crate) rem: f32,
    #[serde(skip)]
    pub(crate) lane_shown: bool,
    #[serde(skip)]
    pub(crate) touch: bool,
    #[serde(skip)]
    pub(crate) showing: Option<(String, String)>,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
    #[serde(skip)]
    pub(crate) embeds: BTreeMap<(pages_contract::PageId, u64), bool>,
    #[serde(skip)]
    pub(crate) fences: fence_view::Fences,
    #[serde(skip)]
    pub(crate) find: Option<find::PageFind>,
    #[serde(skip)]
    pub(crate) host_draws_found: bool,
    #[serde(skip)]
    pub(crate) host_frames_hear: bool,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            kept: None,
            visits: Default::default(),
            chain: String::new(),
            me: None,
            names: Names::new(),
            faces: Default::default(),
            roster: conversations_contract::view::Names::empty(),
            editing: Default::default(),
            present: Default::default(),
            places: Default::default(),
            filed: Default::default(),
            orders: BTreeMap::new(),
            working: Default::default(),
            turns: Default::default(),
            page_rows: BTreeMap::new(),
            cursor: None,
            shared: Loadable::Idle,
            mine: Loadable::Idle,
            search: TextField::default(),
            hits: Default::default(),
            doc: None,
            left: BTreeMap::new(),
            unmade: BTreeSet::new(),
            slots: Default::default(),
            outbox: None,
            heads: None,
            reading: None,
            focus: Default::default(),
            selected: Selection::default(),
            pointer: Pointer::Up,
            in_hand: None,
            wide: false,
            removing: false,
            unfolded: BTreeSet::new(),
            unfolding: None,
            carrying: view::design::Carrying::default(),
            moved: Vec::new(),
            sizing: None,
            menu: None,
            page_menu: None,
            copied: false,
            side: Side::None,
            talk: discussion::Talk::default(),
            fresh: fresh::Fresh::default(),
            side_w: 0.,
            comments_h: None,
            comments_drawn_h: None,
            history: History::default(),
            landing: None,
            reveal: None,
            reveals: 0,
            listed: Default::default(),
            table_x: BTreeMap::new(),
            contents: sections::Contents::default(),
            pictures: Default::default(),
            note: None,
            link_under: None,
            pending: Vec::new(),
            pending_focus: None,
            struck: Default::default(),
            rem: design::ROOT as f32,
            lane_shown: false,
            touch: false,
            showing: None,
            labels: view::labels::Labels::default(),
            embeds: BTreeMap::new(),
            fences: Default::default(),
            find: None,
            host_draws_found: false,
            host_frames_hear: false,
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
        Capability::Link,
        Capability::Store,
        Capability::Blob,
        Capability::Text,
        Capability::Live,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(360.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.faces = view::faces::Faces::new(cx);
        self.watch(cx);
        self.read_tree(cx);
        self.read_names(cx);
        let hosted = cx.host().hosted();
        cx.spawn(async move |view, cx| {
            let Some(hosted) = hosted.await else { return };
            let _ = view.update(cx, |view, cx| {
                view.host_draws_found = hosted.draws_found_marks();
                view.host_frames_hear = hosted.frames_hear();
                cx.notify();
            });
        })
        .detach();
        match (&self.doc, self.kept) {
            (Some(_), _) => self.stands(cx),
            (None, Some(page)) => self.visit(page, cx),
            (None, None) => self.stand_pages(cx),
        }
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.find_fresh();
        self.rem = window.rem_size().into();
        view::unsent::Slots::settle(self, cx);
        self.lane_shown = ui::blocks::lane_fits(self, cx);
        self.settle_fresh();
        self.touch = window.touch();
        self.settle_since();
        self.settle_pictures(cx);
        self.settle_showing(cx);
        self.settle_labels(cx);
        for command in std::mem::take(&mut self.pending) {
            window.dispatch(command);
        }
        if let Some(row) = self.pending_focus.take() {
            self.focus_row(row, window);
        }
        self.settle_here(cx);
        match window.touch() {
            true => ui::phone::render(self, cx),
            false => ui::render(self, cx),
        }
    }
}

pub use lists::PagesLists;
view::export_notifier!(PagesLists);

export_view!(Pages);
