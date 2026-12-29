//! The pieces the pages are made of: a page's column, its words by tone, and a list of rows walked by
//! the arrow keys.
use view::design::{self, Presses, Stand};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::{COLUMN, Look};
use crate::Metrics;

/// Where the view holds a list.
pub(super) type At<T> = fn(&mut Metrics) -> &mut Option<Paged<T, Metrics>>;

pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn pressed(
    cx: &mut Context<Metrics>,
    does: impl Fn(&mut Metrics, &mut Context<Metrics>) + 'static,
) -> Press {
    Box::new(cx.listener(move |view: &mut Metrics, _: &ClickEvent, _, cx| does(view, cx)))
}

pub(super) fn column(look: Look) -> Div {
    let column = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .py(match look.alone {
            true => design::space::BLOCK,
            false => design::space::XL,
        });
    match look.ladder.touch {
        true => column,
        false => column.max_w(COLUMN),
    }
}

pub(super) fn worded() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
}

pub(super) fn to_come(look: Look<'_>) -> design::Coming<'_> {
    design::coming("metrics-reading", say!(reading), look.ladder, look.theme)
}

pub(super) fn rows_to_come(look: Look) -> AnyElement {
    let rows = to_come(look).rows(design::Lead::Nothing, design::placeholder::PAGE);
    rows.build().into_any_element()
}

pub(super) fn empty(id: &'static str, title: &str, hint: &str, look: Look) -> AnyElement {
    let (title, hint) = (title.to_owned(), hint.to_owned());
    design::empty_state(id, "gauge", title, hint, look.ladder, look.theme).into_any_element()
}

pub(super) fn refused(
    id: &'static str,
    refusal: &Error,
    look: Look,
    cx: &mut Context<Metrics>,
    again: impl Fn(&mut Metrics, &mut Context<Metrics>) + 'static,
) -> AnyElement {
    let why = design::sentence(refusal);
    let why = say!(did_not_read, why = design::clause(&why));
    let retry = pressed(cx, again);
    design::refused(id, why, look.ladder, look.theme, retry).into_any_element()
}

pub(super) fn unread<T: PartialEq + Clone + 'static>(
    id: &'static str,
    list: Option<&Paged<T, Metrics>>,
    of: At<T>,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Option<AnyElement> {
    let Some(list) = list else {
        return Some(rows_to_come(look));
    };
    if let Some(refusal) = list.failed() {
        let again = move |view: &mut Metrics, cx: &mut Context<Metrics>| {
            if let Some(list) = of(view) {
                list.reread(cx);
            }
        };
        return Some(refused(id, refusal, look, cx, again));
    }
    list.is_loading().then(|| rows_to_come(look))
}

pub(super) fn more<T: PartialEq + Clone + 'static>(
    id: &'static str,
    list: &Paged<T, Metrics>,
    of: At<T>,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Option<AnyElement> {
    let press = pressed(cx, move |view, cx| {
        if let Some(list) = of(view) {
            list.more(cx);
        }
    });
    let names = (id, "figures");
    let more = design::show_more(list.further(), names, look.ladder, look.theme, press);
    more.map(IntoElement::into_any_element)
}

/// One row of a list: what it is, how it stands, and under it what that is seen beside.
pub(super) struct Row {
    pub(super) id: String,
    pub(super) head: Option<String>,
    pub(super) title: String,
    pub(super) about: String,
    pub(super) value: String,
    pub(super) is_open: bool,
    pub(super) address: Option<String>,
    pub(super) press: Press,
}

/// A list of rows, named and walked by the arrow keys from where it stands.
pub(super) struct Rows {
    pub(super) id: &'static str,
    pub(super) named: String,
    pub(super) goes_on: bool,
    pub(super) stands: fn(&mut Metrics) -> &mut Stand,
}

impl Rows {
    pub(super) fn drawn(
        self,
        stand: &Stand,
        rows: Vec<Row>,
        look: Look,
        cx: &mut Context<Metrics>,
    ) -> Stateful<Div> {
        let (ladder, theme) = (look.ladder, look.theme);
        let stands = self.stands;
        let moved = cx.processor(move |view: &mut Metrics, stand: Stand, _, cx| {
            *stands(view) = stand;
            cx.notify();
        });
        let mut held = Vec::new();
        let mut drawn = Vec::new();
        for row in rows {
            let head = row.head.map(|head| {
                let id = format!("{}-head", row.id);
                design::section_head(id, head, ladder, theme)
            });
            let about = (!row.about.is_empty())
                .then(|| design::row_caption(row.about.clone(), ladder, theme));
            let words = design::row_words(design::row_title(row.title.clone(), ladder, theme));
            let value = div()
                .flex_none()
                .text_type(ladder.body)
                .child(row.value.clone());
            let element = design::row(SharedString::from(row.id.clone()), ladder, theme)
                .min_h(ladder.row_tall)
                .aria_label(design::heard([row.title, row.value, row.about]))
                .when_some(row.address, |element, address| element.resource(address))
                .when(row.is_open, |element| element.bg(theme.sidebar_raised))
                .child(words.children(about))
                .child(value);
            held.push(Presses::of(row.id).press(row.press));
            drawn.push((head, element, row.is_open));
        }
        let list = design::options(self.id, self.named, stand, held, moved);
        let (list, made) = design::partly(list, self.goes_on);
        let drawn = drawn.into_iter().enumerate();
        let drawn = drawn.map(|(at, (head, element, is_open))| {
            let element = element.when(made.is_lit(at), |element| element.bg(theme.hover));
            div()
                .flex()
                .flex_col()
                .children(head)
                .child(made.option(at, element, is_open))
        });
        list.flex().flex_col().children(drawn)
    }
}
