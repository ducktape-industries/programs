//! How Software reads on screen: the shelf beside the picked row's pane; on a phone, and where the two
//! do not fit, the shelf on its page and each row on one of its own.
use view::design::{Kind, Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use self::detail::Named;
use crate::shelf::Shelf;
use crate::{Busy, Place, Software};

mod adding;
mod all;
mod codes;
mod core;
mod detail;
mod list;
mod own;
mod released;
mod undo;
mod unread;
mod update;
mod vote;
mod words;

pub use words::{joined, searched, title};

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a Software,
    shelf: &'a Shelf,
    ladder: &'a Ladder,
    theme: &'a Theme,
    one_page: bool,
}

fn full_title(on: On, title: String) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_type(on.ladder.body)
        .text_color(on.theme.foreground)
        .child(title)
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

fn danger(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.danger)
        .child(words.into())
}

fn warning(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.warning)
        .child(words.into())
}

fn went(on: On, acts: &[Busy]) -> Vec<Div> {
    let refused = |(index, line): (usize, &String)| {
        let line = danger(line.clone(), on).id(("apps-problem", index));
        div().child(design::alerted(line))
    };
    let problems = on.view.said(acts).iter().enumerate().map(refused);
    let again = on.view.needs_press(acts).then(|| {
        let line =
            design::quiet(say!(everything_is_ready_press_once), on.theme).id("apps-press-again");
        div().child(design::announced(line))
    });
    problems.chain(again).collect()
}

/// What the press waits for while code of it is on its way to the network (`puts.rs`).
fn under_way(on: On, busy: Busy) -> Option<Stateful<Div>> {
    let waits = on.view.is_putting && on.view.busy == Some(busy);
    waits.then(|| {
        design::quiet(say!(validators_computers_take_new_code), on.theme).id("apps-under-way")
    })
}

fn unread(id: &'static str, words: impl Into<SharedString>, on: On) -> Div {
    div().child(design::announced(danger(words, on).id(id)))
}

/// The page of the program that counts the votes, at `path`.
fn at_the_validators(on: On, path: &[&str]) -> Option<String> {
    let program = on.shelf.pack.filler(abi::role::VALIDATORS)?;
    ducklink::mint(&on.view.chain, program, path)
}

/// Where the program that keeps the network's computers says which of them run `app`, and its owner
/// starts and stops it there.
fn at_the_computers(on: On, app: &str) -> Option<String> {
    let program = on.shelf.pack.filler(abi::role::HALO)?;
    let path: Vec<&str> = ["run"].into_iter().chain(app.split('/')).collect();
    ducklink::mint(&on.view.chain, program, &path)
}

fn to_network_settings(id: &'static str, on: On) -> Option<Div> {
    let link = at_the_validators(on, &["settings"])?;
    let verb = design::open_button(id, say!(open_network_settings), link, on.ladder, on.theme);
    Some(div().flex().child(verb))
}

/// A press that waits while another act goes on, and turns while `busy` is its own.
fn verb(
    on: On,
    (id, label): (&'static str, String),
    kind: Kind,
    busy: Busy,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let verb = design::button(id, label, on.ladder, on.theme, pressed)
        .kind(kind)
        .enabled(on.view.busy.is_none())
        .busy(on.view.busy == Some(busy));
    div().flex().child(verb)
}

fn strong(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

fn heading(id: &'static str, words: impl Into<SharedString>, on: On) -> Stateful<Div> {
    strong(words, on).id(id).role(Role::Heading).aria_level(3)
}

pub fn gives_the_shelf_the_keys(window: &mut Window) {
    if !window.touch() {
        window.focus(list::ID);
    }
}

/// Back of a page over the shelf, and beside it the way to the shelf where Back leads past it.
fn over_the_shelf(view: &Software, cx: &mut Context<Software>) -> Nav {
    let back = cx.listener(|view: &mut Software, _: &ClickEvent, window, cx| {
        view.step_back(window, cx);
    });
    if !view.visits.landed_on(1) {
        return Nav::back(1, back);
    }
    let shelf = cx.listener(|view: &mut Software, _: &ClickEvent, window, cx| {
        view.step_under(window, cx);
    });
    Nav::landed(1, back, say!(software), shelf)
}

fn pane(on: On, place: &Place, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    match place {
        Place::Core => core::node(on, by, cx),
        Place::Halo => core::halo(on, by, cx),
        Place::App(app) if on.shelf.pack.is_own(app) => own::pane(on, app, by, cx),
        Place::App(app) => detail::pane(on, app, by, cx),
        Place::All => all::pane(on, by, cx),
        Place::Own => own::adds(on, by, cx),
    }
}

fn shown(on: On, cx: &mut Context<Software>) -> AnyElement {
    let page = || design::page("apps-page", say!(software), Nav::Child, on.ladder, on.theme);
    let place = on.view.place();
    let on_its_page = on.one_page && on.view.is_on_its_page();
    if on_its_page {
        let name = match place.app() {
            Some(app) => on.shelf.pack.words(app).name.to_owned(),
            None => title(Some(on.shelf), &place),
        };
        let runs_as = place.app().filter(|app| *app != name).map(str::to_owned);
        let nav = over_the_shelf(on.view, cx);
        let page = design::page("apps-app-page", name, nav, on.ladder, on.theme);
        let page = match runs_as {
            Some(app) => page.caption(app),
            None => page,
        };
        let pane = pane(on, &place, Named::ByTheHead, cx);
        return page.child(pane).into_any_element();
    }
    let nowhere = on.view.unlisted().map(|app| {
        let dismiss = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| {
            view.go_to_the_shelf(cx);
        });
        design::opens_nothing(app, on.ladder, on.theme, dismiss)
    });
    let page = page().caption(words::caption(on)).over_content(nowhere);
    let page = match on.shelf.lists_all() {
        true => page.trailing(own::way_to_add(on, cx)),
        false => page,
    };
    if on.one_page {
        return page
            .child(list::side(on, None, cx).flex_1())
            .into_any_element();
    }
    let side = list::side(on, Some(&place), cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(on.theme.border);
    let body = div().flex().flex_1().min_h(px(0.)).child(side).child(pane(
        on,
        &place,
        Named::ByThePane,
        cx,
    ));
    page.child(body).into_any_element()
}

fn unlisted(
    view: &Software,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Software>,
) -> AnyElement {
    let page = design::page("apps-page", say!(software), Nav::Child, ladder, theme);
    let Loadable::Failed(refusal) = &*view.roster else {
        let apps = design::coming("apps-reading", say!(reading_what_runs_here), ladder, theme);
        let apps = apps.rows(design::Lead::Icon, design::placeholder::PAGE);
        return page.child(apps.build()).into_any_element();
    };
    let retry = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.read_again(cx));
    let words = design::sentence(refusal);
    page.child(design::refused("apps", words, ladder, theme, retry))
        .into_any_element()
}

impl Render for Software {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let one_page = design::one_page(design::widths::SIDE, cx);
        let ladder = &window.ladder();
        let view = &*self;
        let page = match &view.shelf {
            Some(shelf) => {
                let on = On {
                    view,
                    shelf,
                    ladder,
                    theme: &theme,
                    one_page,
                };
                shown(on, cx)
            }
            None => unlisted(view, ladder, &theme, cx),
        };
        let found = view.shelf.as_ref().and_then(|shelf| view.found(shelf));
        let pops = view.is_on_its_page() && view.visits.pops(1);
        let deeper = one_page & view.shelf.is_some() & pops;
        div()
            .id("apps")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Software, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
            .child(self.results.told(cx))
            .child(self.told.tells("found", found, cx))
    }
}
