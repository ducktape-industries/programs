//! Pages: the program's pages, edited block by block, each edit sent as it is made and others' heard
//! as they land, with history, versions and block comments. Model `doc.rs`, sync `sync.rs`/`blocks.rs`,
//! the program `page.rs`/`store.rs`, history `history.rs`, comments `comments.rs`, tree `tree.rs`.
mod blocks;
mod comments;
mod doc;
mod edit;
mod history;
mod inline;
mod keys;
mod lists;
mod md;
mod page;
mod pointer;
mod sections;
mod store;
mod sync;
mod tree;
mod ui;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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

/// How the open page stands against the program: all landed, edited, an edit in flight, refused.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Saving {
    #[default]
    Saved,
    Edited,
    Sending,
    Refused(String),
}

/// What the side of a wide pane shows beside the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    None,
    /// The page's runs and versions.
    History,
    /// The page's discussion as a chat room, each block's thread a message in it.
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
    pub(crate) active: usize,
}

#[derive(Default)]
pub(crate) struct Talk {
    pub(crate) threads: Loadable<Vec<pages::Threaded>>,
    pub(crate) followers: Loadable<Vec<pages::AccountNumber>>,
    pub(crate) open: std::collections::BTreeMap<pages::BlockId, Opened>,
    pub(crate) feed: crate::comments::Feed,
}

#[derive(Default)]
pub(crate) struct Opened {
    pub(crate) notes: Loadable<Vec<pages::Note>>,
    pub(crate) draft: TextField,
    pub(crate) pending: Option<Pending>,
    pub(crate) refused: Option<String>,
    pub(crate) menu_active: usize,
    pub(crate) menu_closed: bool,
    pub(crate) list: view::ScrollHandle,
}

pub(crate) struct Pending {
    pub(crate) sent: u64,
    pub(crate) text: String,
    pub(crate) marks: Vec<pages::Marked>,
    pub(crate) typed: String,
    pub(crate) tokens: Vec<view::wire::TextToken>,
    pub(crate) frame: Option<([u8; 32], u64)>,
    pub(crate) known: usize,
}

/// A page asked to be made: its frame settles on the chain's heads before it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Making {
    pub(crate) page: pages::PageId,
    pub(crate) link: Option<(pages::PageId, u64)>,
    pub(crate) frame: ([u8; 32], u64),
}

#[derive(Serialize, Deserialize)]
pub struct Pages {
    pub(crate) kept: Option<pages::PageId>,
    #[serde(default)]
    pub(crate) trail: Vec<pages::PageId>,
    #[serde(skip)]
    pub(crate) chain: String,
    #[serde(skip)]
    pub(crate) me: Option<u64>,
    #[serde(skip)]
    pub(crate) my_name: Option<String>,
    #[serde(skip)]
    pub(crate) names: Names,
    #[serde(skip)]
    pub(crate) roster: conversations::view::Names,
    #[serde(skip)]
    pub(crate) editing: Loadable<Vec<pages::Editor>>,
    #[serde(skip)]
    pub(crate) shared: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) mine: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) search: TextField,
    #[serde(skip)]
    pub(crate) doc: Option<Doc>,
    #[serde(skip)]
    pub(crate) reading: Option<pages::PageId>,
    #[serde(skip)]
    pub(crate) making: Option<Making>,
    #[serde(skip)]
    pub(crate) saving: Saving,
    #[serde(skip)]
    pub(crate) stale: bool,
    #[serde(skip)]
    pub(crate) focus: Option<u64>,
    #[serde(skip)]
    pub(crate) selected: Selection,
    #[serde(skip)]
    pub(crate) pointer: Pointer,
    #[serde(default)]
    pub(crate) wide: bool,
    pub(crate) removing: bool,
    #[serde(default)]
    pub(crate) unfolded: BTreeSet<pages::PageId>,
    #[serde(skip)]
    pub(crate) unfolding: Option<pages::PageId>,
    #[serde(skip)]
    pub(crate) drag: Option<tree::Drag>,
    #[serde(skip)]
    pub(crate) drawn_rows: BTreeMap<pages::PageId, Bounds<Pixels>>,
    #[serde(skip)]
    pub(crate) menu: Option<Menu>,
    #[serde(skip)]
    pub(crate) side: Side,
    #[serde(skip)]
    pub(crate) talk: Talk,
    #[serde(skip)]
    pub(crate) history: History,
    #[serde(skip)]
    pub(crate) landing: Option<Landing>,
    #[serde(skip)]
    pub(crate) reveal: Option<(u64, u64)>,
    #[serde(skip)]
    pub(crate) reveals: u64,
    #[serde(skip)]
    pub(crate) contents: sections::Contents,
    #[serde(skip)]
    pub(crate) sends: u64,
    #[serde(skip)]
    pub(crate) pictures: std::collections::BTreeMap<String, Loadable<Option<Arc<Image>>>>,
    #[serde(skip)]
    pub(crate) note: Option<String>,
    #[serde(skip)]
    pub(crate) link_under: Option<(u64, String)>,
    #[serde(skip)]
    pub(crate) pending: Vec<view::wire::WidgetCommand>,
    #[serde(skip)]
    pub(crate) pending_focus: Option<u64>,
    #[serde(skip)]
    pub(crate) width: f32,
    #[serde(skip)]
    pub(crate) touch: bool,
    #[serde(skip)]
    pub(crate) showing: Option<(String, String)>,
    #[serde(skip)]
    pub(crate) labels: view::labels::Labels,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            kept: None,
            trail: Vec::new(),
            chain: String::new(),
            me: None,
            my_name: None,
            names: Names::new(),
            roster: conversations::view::Names::empty(),
            editing: Loadable::Idle,
            shared: Loadable::Idle,
            mine: Loadable::Idle,
            search: TextField::default(),
            doc: None,
            reading: None,
            making: None,
            saving: Saving::Saved,
            stale: false,
            focus: None,
            selected: Selection::default(),
            pointer: Pointer::Up,
            wide: false,
            removing: false,
            unfolded: BTreeSet::new(),
            unfolding: None,
            drag: None,
            drawn_rows: BTreeMap::new(),
            menu: None,
            side: Side::None,
            talk: Talk::default(),
            history: History::default(),
            landing: None,
            reveal: None,
            reveals: 0,
            contents: sections::Contents::default(),
            sends: 0,
            pictures: Default::default(),
            note: None,
            link_under: None,
            pending: Vec::new(),
            pending_focus: None,
            width: 0.,
            touch: false,
            showing: None,
            labels: view::labels::Labels::default(),
        }
    }
}

impl View for Pages {
    const NAME: &'static str = words::NAME;
    const ORDER: Option<u32> = Some(4);
    const DESCRIPTION: &'static str = "The network's pages, edited together block by block, with their history, versions and comments.";
    const ICON: &'static str = "icons/file-text.svg";
    const TINT: Tint = Tint::Amber;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Op,
        Capability::Clipboard,
        Capability::Link,
        Capability::Store,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(360.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.watch(cx);
        self.read_tree(cx);
        self.read_names(cx);
        if let Some(page) = self.kept {
            self.visit(page, cx);
        }
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.width = window.viewport_size().width.into();
        self.touch = window.touch();
        self.settle_since();
        self.settle_pictures(cx);
        self.settle_showing(cx);
        self.settle_labels(cx);
        for command in std::mem::take(&mut self.pending) {
            window.dispatch(command);
        }
        if let Some(row) = self.pending_focus.take() {
            window.focus(ElementId::Name(doc::field_id(row).into()));
        }
        match window.touch() {
            true => ui::phone::render(self, cx),
            false => ui::render(self, cx),
        }
    }
}

pub use lists::PagesLists;
#[cfg(feature = "notifier")]
view::export_notifier!(PagesLists);

#[cfg(not(feature = "notifier"))]
export_view!(Pages);
