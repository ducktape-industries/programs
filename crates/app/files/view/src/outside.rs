//! The file shown as somebody with no account may be let at it by a link (shareable-view). Files shows
//! outside no folder, no link, no file that a sealed folder holds and none out of a zip.
use files_contract::{NodeRow, PROGRAM};
use identity_role::ResourceAddress;
use shareable_view::{OpenLinks, Shares, Thing, ui};
use view::prelude::*;

use crate::state::{Route, name_of};
use crate::{Cx, Files, Kit};

/// The kind files knows a file by where it shows one outside.
const FILE: &str = "file";
const BUTTON: &str = "files/outside";
const GLYPH: &str = "link";

impl Shares for Files {
    fn links(&mut self) -> &mut OpenLinks {
        &mut self.links
    }

    fn reader(&self) -> Option<u64> {
        self.reader.account
    }

    fn chain(&self) -> &str {
        &self.chain
    }
}

fn address(path: &str) -> ResourceAddress {
    ResourceAddress {
        program: PROGRAM.to_owned(),
        kind: FILE.to_owned(),
        id: path.to_owned(),
    }
}

impl Files {
    pub(crate) fn leads_to_its_links(&mut self, path: &str, cx: &mut Context<Self>) {
        shareable_view::leads_to(self, address(path), cx);
    }

    pub(crate) fn settle_outside(&mut self, cx: &mut Context<Self>) {
        let thing = self.shown_to_everyone();
        shareable_view::settle(self, thing, cx);
    }

    fn shown_to_everyone(&self) -> Option<Thing> {
        let Route::File(path) = self.page() else {
            return None;
        };
        let file = self.file_at(path)?;
        let is_a_file = matches!(file.file()?.node, NodeRow::File { .. });
        let lies_open = file.sealed.is_none() & file.zip.is_none();
        (is_a_file & lies_open).then(|| Thing {
            place: address(path),
            name: name_of(path).to_owned(),
        })
    }

    pub(crate) fn opens_outside(&self, path: &str) -> bool {
        let is_shown = matches!(self.page(), Route::File(shown) if shown == path);
        is_shown & self.links.has_a_thing()
    }

    fn shown<'a>(&'a self, k: &'a Kit) -> ui::Shown<'a> {
        ui::Shown {
            chain: &self.chain,
            reader: self.reader.account,
            ladder: &k.ladder,
            theme: &k.theme,
        }
    }
}

pub(crate) fn line(view: &Files, cx: Cx, k: &Kit) -> Option<AnyElement> {
    ui::line(&view.links, view.shown(k), cx)
}

pub(crate) fn sheet(view: &Files, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let drawn = ui::Drawn {
        links: &view.links,
        shared: &view.shared,
        faces: view.accounts.faces(),
        shown: view.shown(k),
    };
    ui::sheet(drawn, cx)
}

pub(crate) fn button(view: &Files, path: &str, cx: Cx, k: &Kit) -> Option<AnyElement> {
    if !view.opens_outside(path) {
        return None;
    }
    let shows = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| {
        shareable_view::open(view, cx);
    });
    let button =
        design::button(BUTTON, ui::CALLED, &k.ladder, &k.theme, shows).kind(design::Kind::Outline);
    Some(button.into_any_element())
}

/// The same among the rows of a phone's sheet, which it takes the place of.
pub(crate) fn row(view: &Files, path: &str, cx: Cx, k: &Kit) -> Option<AnyElement> {
    if !view.opens_outside(path) {
        return None;
    }
    let shows = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| {
        view.close_sheet(cx);
        shareable_view::open(view, cx);
    });
    let row = design::sheet_row(BUTTON, ui::CALLED, &k.ladder, &k.theme, shows);
    Some(row.icon(GLYPH).into_any_element())
}
