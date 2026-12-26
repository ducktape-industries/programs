//! How Apps reads on screen: the shelf beside the picked app's pane; on a phone, and where the two do
//! not fit, the shelf on its page and each app on one of its own.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use self::detail::Named;
use crate::shelf::Shelf;
use crate::{Apps, Busy};

mod adding;
mod codes;
mod detail;
mod list;
mod released;
mod undo;
mod unread;
mod update;
mod words;

pub use words::{NONE_MATCH, joined};

const PRESS_AGAIN: &str = "Everything is ready. Press once more to go on.";

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a Apps,
    shelf: &'a Shelf,
    ladder: &'a Ladder,
    theme: &'a Theme,
    one_page: bool,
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
        let line = design::quiet(PRESS_AGAIN, on.theme).id("apps-press-again");
        div().child(design::announced(line))
    });
    problems.chain(again).collect()
}

fn unread(id: &'static str, words: impl Into<SharedString>, on: On) -> Div {
    div().child(design::announced(danger(words, on).id(id)))
}

fn to_network_settings(id: &'static str, on: On) -> Option<Div> {
    let mut roles = on.shelf.pack.roles.iter();
    let (_, settings) = roles.find(|(role, _)| role == abi::role::VALIDATORS)?;
    let link = ducklink::mint(&on.view.chain, settings, &[])?;
    let verb = design::open_button(id, "Open Network settings", link, on.ladder, on.theme);
    Some(div().flex().child(verb))
}

fn strong(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

fn heading(words: impl Into<SharedString>, on: On) -> Stateful<Div> {
    let words = words.into();
    strong(words.clone(), on)
        .id(ElementId::Name(format!("apps-head-{words}").into()))
        .role(Role::Heading)
        .aria_level(3)
}

fn back(cx: &mut Context<Apps>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|view: &mut Apps, _: &ClickEvent, window, cx| {
        view.back(cx);
        if !window.touch() {
            window.focus(list::ID);
        }
    })
}

fn shown(on: On, cx: &mut Context<Apps>) -> AnyElement {
    let page = || design::page("apps-page", "Apps", Nav::Child, on.ladder, on.theme);
    let Some(app) = on.view.app() else {
        let unread = unread::parts(on, cx);
        if !unread.is_empty() {
            return page().children(unread).into_any_element();
        }
        let empty = design::empty_state(
            "apps-empty",
            "package",
            "No catalog here",
            words::OFFERS_NOTHING,
            on.ladder,
            on.theme,
        );
        return page().child(empty).into_any_element();
    };
    let on_its_page = on.one_page && on.view.opened;
    if on_its_page {
        let name = on.shelf.title(&app).to_owned();
        let back = Nav::back(1, back(cx));
        let page = design::page("apps-app-page", name, back, on.ladder, on.theme);
        let page = page.caption(app.clone());
        let pane = detail::pane(on, &app, Named::ByTheHead, cx);
        return page.child(pane).into_any_element();
    }
    let page = match words::caption(on) {
        Some(caption) => page().caption(caption),
        None => page(),
    };
    if on.one_page {
        return page
            .child(list::side(on, None, cx).flex_1())
            .into_any_element();
    }
    let side = list::side(on, Some(&app), cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(on.theme.border);
    let body = div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .child(side)
        .child(detail::pane(on, &app, Named::ByThePane, cx));
    page.child(body).into_any_element()
}

fn unlisted(view: &Apps, ladder: &Ladder, theme: &Theme, cx: &mut Context<Apps>) -> AnyElement {
    let page = design::page("apps-page", "Apps", Nav::Child, ladder, theme);
    let Loadable::Failed(refusal) = &*view.roster else {
        let reading = design::waiting("apps-reading", "Reading", theme);
        let reading = div().p(design::space::BLOCK).child(reading);
        return page.child(reading).into_any_element();
    };
    let retry = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.read_again(cx));
    let words = design::sentence(refusal);
    page.child(design::refused("apps", words, ladder, theme, retry))
        .into_any_element()
}

impl Render for Apps {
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
        let deeper = one_page & view.shelf.is_some() & view.opened;
        div()
            .id("apps")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Apps, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
            .child(self.results.told(cx))
            .child(self.told.tells("found", found, cx))
    }
}
