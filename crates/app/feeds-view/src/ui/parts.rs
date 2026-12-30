//! The pieces the pages are made of: a page's column, its verbs, why something did not go through, and a
//! list of rows walked by the arrow keys.
use view::design::{Presses, Stand};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::{COLUMN, Look};
use crate::Feeds;
use crate::words::Said;

pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn pressed(
    cx: &mut Context<Feeds>,
    does: impl Fn(&mut Feeds, &mut Context<Feeds>) + 'static,
) -> Press {
    Box::new(cx.listener(move |view: &mut Feeds, _: &ClickEvent, _, cx| does(view, cx)))
}

/// An open page's words and controls, one under the other.
pub(super) fn column(look: Look) -> Div {
    let column = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(match look.alone {
            true => design::space::BLOCK,
            false => design::space::XL,
        });
    match look.ladder.touch {
        true => column,
        false => column.max_w(COLUMN),
    }
}

fn to_come(look: Look<'_>) -> design::Coming<'_> {
    design::coming("feeds-reading", say!(reading), look.ladder, look.theme)
}

pub(super) fn page_to_come(look: Look) -> AnyElement {
    let shapes = to_come(look)
        .inset()
        .head(design::Lead::Nothing)
        .facts(design::placeholder::ROWS);
    column(look).child(shapes.build()).into_any_element()
}

pub(super) fn ink(said: &Said, theme: &Theme) -> Hsla {
    match said.is_bad {
        true => theme.danger,
        false => theme.muted,
    }
}

/// Why the last thing asked for did not go through.
pub(super) fn refused(view: &Feeds, look: Look) -> Option<Stateful<Div>> {
    let said = view.refused.clone()?;
    let line = div()
        .id("feeds-refused")
        .text_color(look.theme.danger)
        .child(said);
    Some(design::alerted(line))
}

pub(super) fn verbs(look: Look) -> Div {
    let verbs = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .pt(design::space::XS);
    match look.ladder.touch {
        true => verbs.flex_col().items_stretch(),
        false => verbs.flex_wrap(),
    }
}

/// One row of a list: its name, what is said of it, and the page it opens.
pub(super) struct Row {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) about: Said,
    pub(super) is_open: bool,
    pub(super) address: Option<String>,
    pub(super) press: Press,
}

/// A list that is read a page at a time: what it is called, where it is held, which of it goes before
/// the rest, and what it says where there is nothing in it.
pub(super) struct Listed<T: 'static> {
    pub(super) id: &'static str,
    pub(super) more: &'static str,
    pub(super) named: &'static str,
    pub(super) none: &'static str,
    pub(super) held: fn(&mut Feeds) -> Option<&mut Paged<T, Feeds>>,
    pub(super) stands: fn(&mut Feeds) -> &mut Stand,
    pub(super) leads: fn(&T) -> bool,
    /// Whether it stands on an open page, whose words those of its rows are then in line with.
    pub(super) is_on_a_page: bool,
}

impl<T: PartialEq + Clone + 'static> Listed<T> {
    pub(super) fn drawn(
        self,
        held: Option<&Paged<T, Feeds>>,
        stand: &Stand,
        row: impl Fn(&T, &mut Context<Feeds>) -> Row,
        look: Look,
        cx: &mut Context<Feeds>,
    ) -> AnyElement {
        let list_held = self.held;
        let is_on_a_page = self.is_on_a_page;
        let in_line = |rows: Div| match is_on_a_page {
            true => rows.mx(-design::space::BLOCK),
            false => rows,
        };
        let coming = || {
            let rows = to_come(look).rows(design::Lead::Nothing, design::placeholder::ROWS);
            in_line(div()).child(rows.build()).into_any_element()
        };
        let Some(held) = held else {
            return coming();
        };
        if let Some(refusal) = held.failed() {
            let why = design::sentence(refusal);
            let why = say!(this_did_not_read, why = design::clause(&why));
            let retry = pressed(cx, move |view, cx| {
                if let Some(list) = list_held(view) {
                    list.reread(cx);
                }
            });
            return design::refused(self.id, why, look.ladder, look.theme, retry)
                .into_any_element();
        }
        if held.is_loading() {
            return coming();
        }
        if held.rows().is_empty() {
            return design::quiet(self.none, look.theme).into_any_element();
        }
        let (first, rest): (Vec<&T>, Vec<&T>) =
            held.rows().iter().partition(|one| (self.leads)(one));
        let rows: Vec<Row> = { first.iter().chain(&rest) }
            .map(|one| row(one, cx))
            .collect();
        let more = pressed(cx, move |view, cx| {
            if let Some(list) = list_held(view) {
                list.more(cx);
            }
        });
        let names = (self.more, self.named);
        let more = design::show_more(held.further(), names, look.ladder, look.theme, more);
        in_line(div())
            .flex()
            .flex_col()
            .child(self.walked(stand, rows, held.goes_on(), look, cx))
            .children(more)
            .into_any_element()
    }

    /// The rows, walked by the arrow keys from where the list stands.
    fn walked(
        &self,
        stand: &Stand,
        rows: Vec<Row>,
        goes_on: bool,
        look: Look,
        cx: &mut Context<Feeds>,
    ) -> Stateful<Div> {
        let (ladder, theme) = (look.ladder, look.theme);
        let stands = self.stands;
        let moved = cx.processor(move |view: &mut Feeds, stand: Stand, _, cx| {
            *stands(view) = stand;
            cx.notify();
        });
        let mut held = Vec::new();
        let mut drawn = Vec::new();
        for row in rows {
            let ink = ink(&row.about, theme);
            let about = design::row_caption(row.about.said.clone(), ladder, theme);
            let title = design::row_title(row.title.clone(), ladder, theme);
            let words = design::row_words(title).child(about.text_color(ink));
            let element = design::row(SharedString::from(row.id.clone()), ladder, theme)
                .min_h(ladder.row_tall)
                .aria_label(design::heard([row.title, row.about.said]))
                .when_some(row.address, |element, address| element.resource(address))
                .when(row.is_open, |element| element.bg(theme.sidebar_raised))
                .child(words);
            held.push(Presses::of(row.id).press(row.press));
            drawn.push((element, row.is_open));
        }
        let list = design::options(self.id, self.named, stand, held, moved);
        let (list, made) = design::partly(list, goes_on);
        let drawn = drawn.into_iter().enumerate();
        let drawn = drawn.map(|(at, (element, is_open))| {
            let element = element.when(made.is_lit(at), |element| element.bg(theme.hover));
            made.option(at, element, is_open)
        });
        list.flex().flex_col().children(drawn)
    }
}
