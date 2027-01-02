//! The menu a right press opens at the pointer, as the Menu key, Shift+F10
//! or assistive tech's "show menu" opens it at a focused row: on a
//! folder's or a file's row, Open, Copy link and the row's own writes; on
//! the room a folder's list leaves empty, what is made in the folder. Under
//! a finger a held row opens the same as a sheet (`ui/phone/folder.rs`). What
//! a menu holds is [`Files::items`], read again as it is drawn; it opens
//! with [`Files::open_menu`], and an item runs with [`Files::run`]. Where
//! the menu's Copy link leads, and how a link opened into Files is read
//! back, is `actions.rs` ([`link`], [`Files::open_link`]).
use view::Point;
use view::methods::ClipboardWrite;
use view::prelude::*;

use crate::actions::link;
use crate::state::{Note, Route, Sheet, name_of};
use crate::write::Write;
use crate::{Files, words};

pub(crate) const MENU: &str = "files-menu";

pub(crate) fn entry_key(path: &str) -> String {
    format!("files/entry/{}", name_of(path))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum On {
    Entry(String),
    Folder(String),
    Place { path: String, back: String },
}

impl On {
    pub(crate) fn path(&self) -> &str {
        match self {
            On::Entry(path) | On::Folder(path) | On::Place { path, .. } => path,
        }
    }
}

pub(crate) struct Menu {
    pub(crate) on: On,
    pub(crate) at: Option<Point<Pixels>>,
    pub(crate) active: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Open(Route),
    CopyLink(String),
    Write(Write),
    Place(String),
}

impl Files {
    pub(crate) fn items(&self, on: &On) -> Vec<Item> {
        let path = match on {
            On::Folder(folder) => {
                return self.made_in(folder).into_iter().map(Item::Write).collect();
            }
            On::Place { path, .. } => {
                let mut items = vec![Item::Place(path.clone())];
                items.extend(link(&self.chain, path).map(Item::CopyLink));
                return items;
            }
            On::Entry(path) => path,
        };
        let Some(entry) = self.entry_at(path) else {
            return Vec::new();
        };
        let mut items = vec![Item::Open(Route::of(entry))];
        items.extend(link(&self.chain, path).map(Item::CopyLink));
        items.extend(self.own(path).into_iter().map(Item::Write));
        items
    }

    pub(crate) fn open_menu(
        &mut self,
        on: On,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_a_rows =
            matches!(on, On::Folder(_)) & at.is_some_and(|at| self.menu_at() == Some(at));
        let opens = !is_a_rows && !self.items(&on).is_empty();
        if !opens {
            return;
        }
        if at.is_some() {
            window.focus(MENU);
        }
        if let On::Entry(path) = &on {
            self.stands_on(path);
        }
        self.show_sheet(Some(Sheet::Menu(Menu { on, at, active: 0 })), cx);
        cx.notify();
    }

    fn menu_at(&self) -> Option<Point<Pixels>> {
        match &self.sheet {
            Some(Sheet::Menu(menu)) => menu.at,
            _ => None,
        }
    }

    pub(crate) fn place_menu(
        &mut self,
        row: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Sheet::Menu(menu)) = &mut self.sheet else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(row.bottom_left());
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(Sheet::Menu(menu)) = &mut self.sheet {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sheet::Menu(menu)) = &self.sheet else {
            return;
        };
        let back = match menu.on.clone() {
            On::Place { back, .. } => back,
            On::Entry(_) | On::Folder(_) => self.list_walked().to_owned(),
        };
        window.focus(back);
        self.show_sheet(None, cx);
        cx.notify();
    }

    pub(crate) fn run(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        match item {
            Item::Open(route) => {
                self.keys_go_to_the_list();
                self.open(route, cx)
            }
            Item::Place(path) => {
                self.keys_go_to_the_list();
                self.open_from_places(Route::Folder(path), cx)
            }
            Item::CopyLink(link) => {
                self.close_menu(window, cx);
                self.copy(link, cx);
            }
            Item::Write(write) => {
                self.opens_a_form_from_a_row();
                self.show_sheet(None, cx);
                self.begin(write, cx);
            }
        }
    }

    fn copy(&mut self, link: String, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ClipboardWrite>(link);
        cx.land(ask, |view, copied, cx| {
            match copied {
                Ok(()) => view.did(Note::LinkCopied, cx),
                Err(refusal) => view.note = Some(Note::Refused(design::sentence(&refusal))),
            }
            cx.notify();
        })
        .detach();
    }
}

impl Item {
    pub(crate) fn slug(&self) -> &'static str {
        match self {
            Item::Open(_) | Item::Place(_) => "open",
            Item::CopyLink(_) => "copy-link",
            Item::Write(write) => write.slug(),
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Item::Open(_) | Item::Place(_) => say!(open),
            Item::CopyLink(_) => say!(copy_link),
            Item::Write(write) => words::verb(write),
        }
    }

    pub(crate) fn glyph(&self) -> &'static str {
        match self {
            Item::Open(Route::Folder(_)) | Item::Place(_) => "folder-open",
            Item::Open(_) => "file",
            Item::CopyLink(_) => "link",
            Item::Write(write) => write.glyph(),
        }
    }
}
