//! How Apps reads on screen: on a desktop the shelf beside the picked app's pane; on a phone the
//! shelf on its page and each app on one of its own.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::Apps;
use crate::shelf::Shelf;

mod adding;
mod codes;
mod computers;
mod detail;
mod following;
mod list;
mod released;
mod update;
mod words;

#[derive(Clone, Copy)]
struct On<'a> {
    view: &'a Apps,
    shelf: &'a Shelf,
    ladder: &'a Ladder,
    theme: &'a Theme,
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

fn problems<'a>(said: &'a [String], on: On<'a>) -> impl Iterator<Item = Div> + 'a {
    said.iter().map(move |line| danger(line.clone(), on))
}

fn code(id: &str) -> Div {
    design::mono(id.to_owned()).whitespace_normal()
}

fn heading(words: impl Into<SharedString>, on: On) -> Div {
    div()
        .text_type(on.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into())
}

fn back(cx: &mut Context<Apps>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = cx.entity().downgrade();
    move |_, _, cx| {
        let _ = entity.update(cx, Apps::back);
    }
}

fn shown(on: On, touch: bool, cx: &mut Context<Apps>) -> AnyElement {
    let page = || design::page("apps-page", "Apps", Nav::Child, on.ladder, on.theme);
    let Some(app) = on.view.app() else {
        let empty = design::empty_state(
            "apps-empty",
            "package",
            "No catalog here",
            "The node this app is connected to offers no apps.",
            on.ladder,
            on.theme,
        );
        return page().child(empty).into_any_element();
    };
    let on_its_page = touch && on.view.opened;
    if on_its_page {
        let name = on.shelf.title(&app).to_owned();
        let back = Nav::back(1, back(cx));
        let page = design::page("apps-app-page", name, back, on.ladder, on.theme);
        let page = match app == crate::following::ID {
            true => page,
            false => page.caption(app.clone()),
        };
        return page.child(detail::pane(on, &app, cx)).into_any_element();
    }
    let caption = words::caption(on);
    if touch {
        return page()
            .caption(caption)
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
        .child(detail::pane(on, &app, cx));
    page().caption(caption).child(body).into_any_element()
}

fn unread(view: &Apps, ladder: &Ladder, theme: &Theme, cx: &mut Context<Apps>) -> AnyElement {
    let page = design::page("apps-page", "Apps", Nav::Child, ladder, theme);
    let Loadable::Failed(refusal) = &*view.shelf else {
        let reading = design::waiting("apps-reading", "Reading", theme);
        let reading = div().p(design::space::BLOCK).child(reading);
        return page.child(reading).into_any_element();
    };
    let retry = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.reread(cx));
    let words = design::sentence(refusal);
    page.child(design::refused("apps", words, ladder, theme, retry))
        .into_any_element()
}

impl Render for Apps {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let shelf = self.shelf.ready().cloned();
        let page = match &shelf {
            Some(shelf) => {
                let on = On {
                    view: self,
                    shelf,
                    ladder,
                    theme: &theme,
                };
                shown(on, touch, cx)
            }
            None => unread(self, ladder, &theme, cx),
        };
        let deeper = touch && shelf.is_some() && self.opened;
        div()
            .id("apps")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Apps, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
    }
}
