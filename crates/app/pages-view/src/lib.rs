//! Pages: the network's markdown files as pages, edited block by block as Notion does, saved to
//! duckfs when the writer leaves a block, switches page or presses ⌘S, and commented on in the
//! page's chat room. Model `doc.rs`, markdown `md.rs`/`inline.rs`, reads and writes `store.rs`.
mod comments;
mod doc;
mod edit;
mod inline;
mod keys;
mod md;
mod merge;
mod store;
mod ui;
mod words;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use view::TextField;
use view::design::Ladder;
use view::prelude::*;

use crate::comments::{Note, Said};
use crate::doc::Doc;
use crate::inline::Names;
use crate::store::Found;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Pages>;

#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub(crate) theme: Theme,
    pub(crate) ladder: Ladder,
}

/// How the open page stands against its file.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Saving {
    #[default]
    Saved,
    Edited,
    Sending,
    Merged(usize),
    Refused(String),
}

/// What the side of a wide pane shows beside the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    None,
    Comments,
    Markdown,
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

/// A comment being written on words of a block.
pub(crate) struct Draft {
    pub(crate) quote: String,
    pub(crate) field: TextField,
}

/// The page's comments: the room's threads, the one open, its replies and the reply drafted.
#[derive(Default)]
pub(crate) struct Talk {
    pub(crate) notes: Loadable<Vec<Note>>,
    pub(crate) open: Option<u64>,
    pub(crate) said: Loadable<Vec<Said>>,
    pub(crate) reply: TextField,
    pub(crate) draft: Option<Draft>,
    pub(crate) sending: bool,
    pub(crate) standing: Option<Standing>,
}

#[derive(Serialize, Deserialize)]
pub struct Pages {
    pub(crate) kept: Option<String>,
    #[serde(skip)]
    pub(crate) chain: String,
    #[serde(skip)]
    pub(crate) me: Option<u64>,
    #[serde(skip)]
    pub(crate) my_name: Option<String>,
    #[serde(skip)]
    pub(crate) names: Names,
    #[serde(skip)]
    pub(crate) shared: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) mine: Loadable<Vec<Found>>,
    #[serde(skip)]
    pub(crate) search: TextField,
    #[serde(skip)]
    pub(crate) doc: Option<Doc>,
    #[serde(skip)]
    pub(crate) reading: Option<String>,
    #[serde(skip)]
    pub(crate) saving: Saving,
    #[serde(skip)]
    pub(crate) save_again: bool,
    #[serde(skip)]
    pub(crate) focus: Option<u64>,
    #[serde(skip)]
    pub(crate) selected: Vec<u64>,
    #[serde(skip)]
    pub(crate) menu: Option<Menu>,
    #[serde(skip)]
    pub(crate) side: Side,
    #[serde(skip)]
    pub(crate) talk: Talk,
    #[serde(skip)]
    pub(crate) reveal: Option<(u64, u64)>,
    #[serde(skip)]
    pub(crate) reveals: u64,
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
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            kept: None,
            chain: String::new(),
            me: None,
            my_name: None,
            names: Names::new(),
            shared: Loadable::Idle,
            mine: Loadable::Idle,
            search: TextField::default(),
            doc: None,
            reading: None,
            saving: Saving::Saved,
            save_again: false,
            focus: None,
            selected: Vec::new(),
            menu: None,
            side: Side::None,
            talk: Talk::default(),
            reveal: None,
            reveals: 0,
            pictures: Default::default(),
            note: None,
            link_under: None,
            pending: Vec::new(),
            pending_focus: None,
            width: 0.,
        }
    }
}

impl View for Pages {
    const NAME: &'static str = words::NAME;
    const DESCRIPTION: &'static str =
        "The network's markdown pages, edited as blocks and commented on in chat.";
    const ICON: &'static str = "icons/file-text.svg";
    const TINT: Tint = Tint::Amber;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(360.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.watch(cx);
        self.read_tree(cx);
        self.read_names(cx);
        if let Some(path) = self.kept.clone() {
            self.open(path, cx);
        }
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.width = window.viewport_size().width.into();
        self.stand_notes(cx);
        self.settle_comments();
        self.settle_pictures(cx);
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

export_view!(Pages);
