//! The pieces the pages are made of: a page's column, its words by tone, its verbs, and a list of
//! rows walked by the arrow keys.
use view::design::{Presses, Stand};
use view::prelude::*;
use view::{Div, Stateful};

use super::{COLUMN, Look};
use crate::Promises;
use crate::words::{Said, Tone};

pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn pressed(
    cx: &mut Context<Promises>,
    does: impl Fn(&mut Promises, &mut Context<Promises>) + 'static,
) -> Press {
    Box::new(cx.listener(move |view: &mut Promises, _: &ClickEvent, _, cx| does(view, cx)))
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

pub(super) fn to_come(look: Look<'_>) -> design::Coming<'_> {
    design::coming("promises-reading", say!(reading), look.ladder, look.theme)
}

pub(super) fn page_to_come(look: Look) -> AnyElement {
    let shapes = to_come(look)
        .inset()
        .head(design::Lead::Nothing)
        .facts(design::placeholder::ROWS);
    column(look).child(shapes.build()).into_any_element()
}

/// The way back to the promise a page is about, where no row over the page has it.
pub(super) fn up(
    said: &str,
    look: Look,
    cx: &mut Context<Promises>,
) -> Option<impl IntoElement + use<>> {
    let up = pressed(cx, |view, cx| view.step_back(cx));
    (!look.alone).then(|| {
        let said = said.to_owned();
        design::back_to("promise-up", said, look.ladder, look.theme, up)
    })
}

pub(super) fn ink(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Quiet => theme.muted,
        Tone::Good => theme.success,
        Tone::Bad => theme.danger,
    }
}

/// Why the last thing asked for did not go through.
pub(super) fn refused(view: &Promises, look: Look) -> Option<Stateful<Div>> {
    let said = view.refused.clone()?;
    let line = div()
        .id("promises-refused")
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

/// What a page is made of below its first lines, by name.
pub(super) fn head(id: &'static str, said: impl Into<SharedString>, look: Look) -> Stateful<Div> {
    design::section_head(id, said, look.ladder, look.theme).px_0()
}

/// One row of a list. One that leads nowhere has no press.
pub(super) struct Row {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) about: Said,
    pub(super) is_open: bool,
    pub(super) address: Option<String>,
    pub(super) press: Option<Press>,
}

/// A list of rows, named and walked by the arrow keys from where it stands.
pub(super) struct Rows {
    pub(super) id: &'static str,
    pub(super) named: &'static str,
    pub(super) goes_on: bool,
    pub(super) stands: fn(&mut Promises) -> &mut Stand,
}

impl Rows {
    pub(super) fn drawn(
        self,
        stand: &Stand,
        rows: Vec<Row>,
        look: Look,
        cx: &mut Context<Promises>,
    ) -> Stateful<Div> {
        let (ladder, theme) = (look.ladder, look.theme);
        let stands = self.stands;
        let moved = cx.processor(move |view: &mut Promises, stand: Stand, _, cx| {
            *stands(view) = stand;
            cx.notify();
        });
        let mut held = Vec::new();
        let mut drawn = Vec::new();
        for row in rows {
            let about = design::row_caption(row.about.said.clone(), ladder, theme);
            let about = about.text_color(ink(row.about.tone, theme));
            let whole_sentence = div()
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .child(row.title.clone());
            let words = design::row_words(whole_sentence);
            let element = design::row(SharedString::from(row.id.clone()), ladder, theme)
                .min_h(ladder.row_tall)
                .aria_label(design::heard([row.title, row.about.said]))
                .when_some(row.address, |element, address| element.resource(address))
                .when(row.is_open, |element| element.bg(theme.sidebar_raised))
                .child(words.child(about));
            let presses = Presses::of(row.id);
            held.push(match row.press {
                Some(press) => presses.press(press),
                None => presses.idle(),
            });
            drawn.push((element, row.is_open));
        }
        let list = design::options(self.id, self.named, stand, held, moved);
        let (list, made) = design::partly(list, self.goes_on);
        let drawn = drawn.into_iter().enumerate();
        let drawn = drawn.map(|(at, (element, is_open))| {
            let element = element.when(made.is_lit(at), |element| element.bg(theme.hover));
            made.option(at, element, is_open)
        });
        list.flex().flex_col().children(drawn)
    }
}
