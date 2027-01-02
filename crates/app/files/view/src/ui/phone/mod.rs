//! Files under a finger: the phone's screens, in the Expo app's kit look
//! (mobile `src/kit/*`). The Expo app has no files screen; its nearest is
//! the code browser, `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx`,
//! whose page-per-folder stack and row shape these follow. One file per
//! screen; the root picks this tree once, from the device (`lib.rs`).
//!
//! The stack is the model's: the places are the root ([`places`]); a
//! folder, a file, the history or a snapshot goes over it with Back, and
//! a sheet over that (the page's writes, what a held row offers, or one write's form). Reads the
//! route and the open sheet; writes Back. The desktop's pages (`ui/*.rs`)
//! are the other design: the reads, routes, writes and words both draw
//! from live outside `ui/`.
use view::Div;
use view::design::Nav;
use view::faces::Wearer;
use view::prelude::*;

use crate::finding::Asked;
use crate::state::{ROOT, Route, Sheet};
use crate::ui::{COPIED_PATH, to_come};
use crate::{Cx, Files, Kit, words};

pub(crate) mod file;
pub(crate) mod folder;
mod history;
mod parts;
mod places;
mod sheets;
mod snapshot;
use parts::*;

pub(crate) fn render(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let page = match view.page().clone() {
        Route::Places => places::places(view, cx, k),
        Route::Folder(path) => folder::folder(view, &path, cx, k),
        Route::File(path) => file::file(view, &path, cx, k),
        Route::Linked(path) => linked(view, &path, cx, k),
        Route::History => history::history(view, cx, k),
        Route::Snapshot(id) => snapshot::snapshot(view, id, cx, k),
        Route::Found(asked) => found(view, &asked, cx, k),
    };
    let sheet = match view.sheet_shown() {
        Some(Sheet::Actions) => sheets::actions(view, cx, k),
        Some(Sheet::Write(form)) => Some(sheets::form(&form.get(), cx, k)),
        Some(Sheet::Menu(menu)) => Some(sheets::menu(view, menu, cx, k)),
        None => None,
    };
    let seal = crate::sealing::sheet(view, cx, &k.ladder, &k.theme);
    let links = crate::outside::sheet(view, cx, k);
    let pops = view.visits.pops(view.on_screen().depth());
    let covers = sheet.is_some() || seal.is_some() || links.is_some() || view.policy_sheet_open();
    let back = (covers || pops)
        .then(|| cx.listener(|view: &mut Files, _: &BackEvent, _, cx| view.back(cx)));
    div()
        .id("files")
        .role(Role::Group)
        .aria_label(say!(files))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(k.ladder.body)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|view: &mut Files, _: &MouseDownEvent, _, _| view.video.leave_tap()),
        )
        .child(page)
        .children(super::coming(view, k))
        .children(sheet)
        .children(crate::policies::sheet(view, &k.ladder, &k.theme))
        .children(seal)
        .children(links)
        .children(view.aloud(cx))
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn linked(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let title = crate::state::name_of(path).to_owned();
    let page = page("files-linked", title, view, cx, k);
    let body = match view.unopened() {
        Some(refusal) => refused("files-linked", refusal, cx, k),
        None => to_come::linked(k),
    };
    let copied = path_to_copy(view, path, cx, k);
    let scroller = scroller("files-page").children(copied);
    page.child(scroller.child(body)).into_any_element()
}

fn found(view: &Files, asked: &Asked, cx: Cx, k: &Kit) -> AnyElement {
    let found = crate::found::found(view, cx, k);
    match pages_deep(view) {
        0 => places::over(view, found, cx, k),
        _ => folder::over(view, asked.folder(), found, cx, k),
    }
}

fn find(view: &Files, cx: Cx, k: &Kit) -> Option<Div> {
    let field = crate::found::field(view, cx, k)?;
    Some(field.px(design::space::BLOCK).py(design::space::SM))
}

fn pages_deep(view: &Files) -> usize {
    let pages = view.on_screen();
    let searches = pages.iter().filter(|page| matches!(page, Route::Found(_)));
    pages.depth() - searches.count()
}

fn nav(view: &Files, cx: Cx) -> Nav {
    match pages_deep(view) {
        0 => {
            let reader = view.reader.account;
            let face = reader.map(|account| view.accounts.faces().of(account));
            Nav::root(face.unwrap_or_else(Wearer::unknown))
        }
        depth => {
            let back = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.step_back(cx));
            if !view.visits.landed_on(view.on_screen().depth()) {
                return Nav::back(depth, back);
            }
            let list = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.step_under(cx));
            Nav::landed(depth, back, name_of_the_page_under(view), list)
        }
    }
}

fn name_of_the_page_under(view: &Files) -> String {
    let mut pages = view.on_screen().clone();
    pages.pop();
    match pages.top() {
        Route::Folder(path) => {
            let home = view.reader.home();
            words::called(path, home.ok().as_deref()).to_owned()
        }
        Route::History => say!(history).to_owned(),
        _ => say!(files).to_owned(),
    }
}
