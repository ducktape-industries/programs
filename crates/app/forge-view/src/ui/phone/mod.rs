//! Forge on a phone: the Expo app's forge stack (`app/(tabs)/forge/**`, `_layout.tsx`), a tree
//! of its own that the view's root picks once under a finger (`lib.rs`), sharing the model with
//! the desktop (`state`, `select`, `navigate`, `actions`) and drawing with the SDK's touch ladder.
//
// Nothing in it asks which pointer it is under. One file per Expo screen, each naming its source:
// `repos` (Forge's root), `repo` (a repository) with its tab bodies in `tabs`, `change` (a
// change), `diff` (one file of its diff), `commit`, `code` (one file of the Code tab),
// `new_change` (New or Edit change) and `review` (Finish your review); the SDK's
// `markdown::phone` is the markdown they render, `lines` the code and diff rows, `parts` what
// several of them draw.
//
// Reads the route (`Nav::pages`), what lies over the page (`Forge::overlay`) and the open form;
// writes Back.
pub(crate) mod change;
mod code;
mod commit;
mod diff;
mod lines;
mod new_change;
mod parts;
mod repo;
mod repos;
mod review;
mod tabs;

use view::design::{Ladder, Nav};
use view::faces::Wearer;
use view::prelude::*;

use crate::Forge;
use crate::id;
use crate::state::{Menu, Overlay, Page, Sheet};
use crate::words;

pub(crate) use lines::Block;
pub(crate) use parts::reading_on;

pub(crate) fn render(forge: &Forge, ladder: &Ladder, cx: &mut Context<Forge>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let page = page(forge, cx, ladder, &theme);
    let sheet = forge
        .overlay()
        .and_then(|overlay| sheet(overlay, forge, cx, ladder, &theme));
    let pops = forge.visits.pops(forge.nav().depth());
    let somewhere = sheet.is_some() || forge.change_form().is_some() || pops;
    div()
        .id(id("forge"))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .when(somewhere, |root| {
            root.on_back(cx.listener(|forge, _: &BackEvent, window, cx| forge.back(window, cx)))
        })
        .child(page)
        .children(sheet)
        .child(forge.told(cx))
        .into_any_element()
}

fn page(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    if let Some(form) = forge.change_form() {
        return new_change::render(forge, form, cx, ladder, theme);
    }
    let nav = match forge.nav().depth() {
        0 => {
            let me = forge.me_principal();
            Nav::root(me.map_or_else(Wearer::unknown, |me| forge.faces().by(&me)))
        }
        depth => {
            let back = cx.listener(|forge, _: &ClickEvent, window, cx| forge.step_back(window, cx));
            let is_on_its_way = forge.nav().linked.is_some();
            match forge.visits.landed_on(depth) {
                _ if is_on_its_way => Nav::arriving(back),
                true => {
                    let show = cx.listener(|forge, _: &ClickEvent, window, cx| {
                        forge.show_page_under(window, cx)
                    });
                    Nav::landed(depth, back, forge.page_under(), show)
                }
                false => Nav::back(depth, back),
            }
        }
    };
    if let Some(absent) = crate::ui::code::absent(forge, cx, theme, ladder) {
        let name = forge.repo_name();
        let whole = ("forge-absent-whole", "The page");
        let absent = parts::under_the_title(whole, [absent], ladder);
        return design::page("forge-page-absent", name, nav, ladder, theme)
            .children(absent)
            .into_any_element();
    }
    match forge.nav().pages().last().copied().unwrap_or(Page::Repos) {
        Page::Repos => repos::render(forge, nav, cx, ladder, theme),
        Page::Repo => repo::render(forge, nav, cx, ladder, theme),
        Page::Change => change::render(forge, nav, cx, ladder, theme),
        Page::File => diff::render(forge, nav, cx, ladder, theme),
        Page::Commit => commit::render(forge, nav, cx, ladder, theme),
        Page::Folder => code::folder(forge, nav, cx, ladder, theme),
        Page::Blob => code::render(forge, nav, cx, ladder, theme),
        Page::Missing => code::missing(forge, nav, cx, ladder, theme),
        Page::Landing => code::landing(forge, nav, cx, ladder, theme),
    }
}

fn sheet(
    overlay: Overlay,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    Some(match overlay {
        Overlay::Menu(menu) => {
            let title = match menu {
                Menu::Ref => words::PICK_A_REF,
                Menu::Head => words::DEFAULT_HEAD,
                Menu::Source => "Source",
                Menu::Target => "Target",
            };
            parts::ref_sheet(forge.dropdown()?, title, forge, cx, ladder, theme)
        }
        Overlay::Sheet(Sheet::About) => repo::about_sheet(forge, cx, ladder, theme),
        Overlay::Sheet(Sheet::ChangeActions) => change::actions_sheet(forge, cx, ladder, theme),
        Overlay::Sheet(Sheet::Grant) => tabs::grant_sheet(forge, cx, ladder, theme),
        Overlay::Sheet(Sheet::Reviewers) => new_change::reviewers_sheet(forge, cx, ladder, theme),
        Overlay::NewRepository => {
            repos::new_repository(forge.repo_form()?, forge, cx, ladder, theme)
        }
        Overlay::FinishReview => review::render(forge, forge.review()?, cx, ladder, theme),
        Overlay::Policy => crate::policies::sheet(forge, ladder, theme)?,
    })
}
