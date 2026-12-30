//! How Encryption reads, alike on a desktop and a phone: a row a thing, and under the one that is
//! pressed who opens it.
use encryption_contract::{CopyState, Opener};
use view::design::{Ladder, Lead, Nav, placeholder};
use view::prelude::*;
use view::{Div, FontWeight, Paged};

use crate::read::Thing;
use crate::{Encryption, words};

struct Page<'a> {
    view: &'a Encryption,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

fn row_id(thing: &Thing) -> String {
    format!("encrypted-{}", thing.of.key())
}

impl Page<'_> {
    fn body(&self, cx: &mut Context<Encryption>) -> AnyElement {
        let Some(things) = &self.view.things else {
            return match self.view.nobody() {
                Some(nobody) => {
                    let what = say!(what_you_can_open_here);
                    nobody
                        .screen(
                            "encrypted-nobody",
                            "key-round",
                            what,
                            self.ladder,
                            self.theme,
                            cx,
                        )
                        .into_any_element()
                }
                None => self.to_come(),
            };
        };
        if let Some(refusal) = things.failed() {
            let why = words::unread(say!(what_you_can_open_did), &refusal.message);
            let again = cx.listener(|view: &mut Encryption, _: &ClickEvent, _, cx| view.read(cx));
            return design::refused("encrypted", why, self.ladder, self.theme, again)
                .into_any_element();
        }
        if things.is_loading() {
            return self.to_come();
        }
        let is_none = things.rows().is_empty() && !things.goes_on();
        if is_none {
            let (title, detail) = (say!(nothing_encrypted_yet), say!(what_you_can_open_and));
            let none = ("encrypted-none", "key-round");
            return design::empty_state(none.0, none.1, title, detail, self.ladder, self.theme)
                .into_any_element();
        }
        let rows: Vec<Div> = (things.rows().iter())
            .map(|thing| self.thing(thing, cx))
            .collect();
        let more = cx.listener(|view: &mut Encryption, _: &ClickEvent, _, cx| {
            if let Some(things) = &mut view.things {
                things.more(cx);
            }
            cx.notify();
        });
        let named = ("encrypted-more", say!(things_you_can_open));
        let more = design::show_more(things.further(), named, self.ladder, self.theme, more);
        div()
            .flex()
            .flex_col()
            .children(rows)
            .children(more)
            .into_any_element()
    }

    fn to_come(&self) -> AnyElement {
        let list = design::coming("encrypted-reading", say!(reading), self.ladder, self.theme);
        let list = list.rows(Lead::Nothing, placeholder::PAGE);
        list.build().into_any_element()
    }

    fn thing(&self, thing: &Thing, cx: &mut Context<Encryption>) -> Div {
        let openers = self.view.unfolded(&thing.of);
        let is_open = openers.is_some();
        let state = words::yours(thing.state);
        let of = thing.of.clone();
        let press = cx.listener(move |view: &mut Encryption, _: &ClickEvent, _, cx| {
            view.press(of.clone(), cx);
        });
        let title = design::row_title(thing.name.clone(), self.ladder, self.theme)
            .font_weight(FontWeight::MEDIUM);
        let caption = design::row_caption(state, self.ladder, self.theme);
        let id = row_id(thing);
        let held = format!("{id}-openers");
        let row = design::row(id, self.ladder, self.theme)
            .min_h(self.ladder.row_tall)
            .role(Role::Button)
            .aria_label(design::heard([thing.name.clone(), state.to_owned()]))
            .aria_expanded(is_open)
            .focusable()
            .on_click(press)
            .child(design::row_words(title).child(caption))
            .child(design::fold_mark(is_open, self.ladder.icon_row).text_color(self.theme.faint))
            .when(is_open, |row| row.border_b_0());
        let openers = openers.map(|openers| self.openers(openers, cx));
        div()
            .child(design::pressed(row, self.ladder))
            .child(design::unfolded(held, openers))
    }

    fn openers(&self, openers: &Paged<Opener, Encryption>, cx: &mut Context<Encryption>) -> Div {
        let part = div()
            .flex()
            .flex_col()
            .pb(design::space::SM)
            .border_b_1()
            .border_color(self.theme.border);
        if let Some(refusal) = openers.failed() {
            let why = words::unread(say!(who_can_open_it_did), &refusal.message);
            let again = cx.listener(|view: &mut Encryption, _: &ClickEvent, _, cx| {
                if let Some(openers) = view.openers() {
                    openers.reread(cx);
                }
            });
            let refused = design::refused("openers", why, self.ladder, self.theme, again);
            return part.child(refused);
        }
        if openers.is_loading() {
            let rows = design::coming("openers-reading", say!(reading), self.ladder, self.theme);
            return part.child(rows.rows(Lead::Face, placeholder::ROWS).build());
        }
        let more = cx.listener(|view: &mut Encryption, _: &ClickEvent, _, cx| {
            if let Some(openers) = view.openers() {
                openers.more(cx);
            }
            cx.notify();
        });
        let named = ("openers-more", say!(people_who_can_open_it));
        let more = design::show_more(openers.further(), named, self.ladder, self.theme, more);
        part.children(openers.rows().iter().map(|opener| self.opener(opener)))
            .children(more)
    }

    fn opener(&self, opener: &Opener) -> Div {
        let face = self.view.accounts.faces().of(opener.account);
        let state = match self.view.session.account == Some(opener.account) {
            true => words::yours(opener.state),
            false => words::theirs(opener.state),
        };
        let name = design::row_title(face.name.clone(), self.ladder, self.theme);
        let caption = design::row_caption(state, self.ladder, self.theme);
        let caption = match opener.state {
            CopyState::Opens => caption,
            _ => caption.text_color(self.theme.foreground),
        };
        div()
            .flex()
            .items_center()
            .gap(design::space::MD)
            .min_h(self.ladder.row_tall)
            .px(design::space::BLOCK)
            .child(design::face(face, self.ladder.avatar, self.theme))
            .child(design::row_words(name).child(caption))
    }
}

impl Render for Encryption {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let page = Page {
            view: self,
            ladder: &ladder,
            theme: &theme,
        };
        let body = div()
            .id("encrypted-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(page.body(cx));
        let title = say!(encryption);
        div()
            .id("encryption")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(design::page("encrypted-page", title, Nav::Child, &ladder, &theme).child(body))
    }
}
