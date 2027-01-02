//! The pieces the pages are made of: a page's column, its words by tone, its verbs, and a list of
//! rows walked by the arrow keys.
use view::design::{Presses, Stand};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::{COLUMN, Look};
use crate::Triggers;
use crate::words::{Said, Tone};

pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn pressed(
    cx: &mut Context<Triggers>,
    does: impl Fn(&mut Triggers, &mut Context<Triggers>) + 'static,
) -> Press {
    Box::new(cx.listener(move |view: &mut Triggers, _: &ClickEvent, _, cx| does(view, cx)))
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
    design::coming("triggers-reading", say!(reading), look.ladder, look.theme)
}

pub(super) fn facts_to_come(count: usize, look: Look) -> AnyElement {
    let shapes = to_come(look).inset().facts(count);
    shapes.build().into_any_element()
}

pub(super) fn page_to_come(look: Look) -> AnyElement {
    let shapes = to_come(look)
        .inset()
        .head(design::Lead::Nothing)
        .facts(design::placeholder::ROWS);
    column(look).child(shapes.build()).into_any_element()
}

/// The way back to the page this one is of, where no row over the page has it.
pub(super) fn up(
    said: &str,
    look: Look,
    cx: &mut Context<Triggers>,
) -> Option<impl IntoElement + use<>> {
    let up = pressed(cx, |view, cx| view.step_back(cx));
    (!look.alone).then(|| {
        let said = said.to_owned();
        design::back_to("trigger-up", said, look.ladder, look.theme, up)
    })
}

pub(super) fn ink(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Quiet => theme.muted,
        Tone::Plain => theme.foreground,
        Tone::Bad => theme.danger,
    }
}

/// Why the last thing asked for did not go through.
pub(super) fn refused(view: &Triggers, look: Look) -> Option<Stateful<Div>> {
    let said = view.refused.clone()?;
    let line = div()
        .id("triggers-refused")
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

/// One row of a list: its name, and what is said of it in a line or several. One that leads nowhere
/// has no press.
pub(super) struct Row {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) about: Vec<Said>,
    pub(super) is_open: bool,
    pub(super) address: Option<String>,
    pub(super) press: Option<Press>,
}

/// What a list is made of, from top to bottom: a row, and what stands between two and is not walked.
pub(super) enum Piece<R = Row> {
    Row(R),
    Between(AnyElement),
}

/// A list that is read a page at a time: what it is called, where it is held, and what it says where
/// it does not read.
pub(super) struct Listed<T: 'static> {
    pub(super) id: &'static str,
    pub(super) more: &'static str,
    pub(super) named: &'static str,
    pub(super) held: fn(&mut Triggers) -> Option<&mut Paged<T, Triggers>>,
    pub(super) stands: fn(&mut Triggers) -> &mut Stand,
    pub(super) refused: fn(&str) -> String,
}

impl<T: PartialEq + Clone + 'static> Listed<T> {
    pub(super) fn drawn(
        self,
        held: Option<&Paged<T, Triggers>>,
        stand: &Stand,
        pieces: impl FnOnce(&[T], &mut Context<Triggers>) -> Vec<Piece>,
        look: Look,
        cx: &mut Context<Triggers>,
    ) -> AnyElement {
        let list_held = self.held;
        let coming = || {
            let rows = to_come(look).rows(design::Lead::Nothing, design::placeholder::ROWS);
            rows.build().into_any_element()
        };
        let Some(held) = held else {
            return coming();
        };
        if let Some(refusal) = held.failed() {
            let why = (self.refused)(design::clause(&design::sentence(refusal)));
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
        let pieces = pieces(held.rows(), cx);
        let more = pressed(cx, move |view, cx| {
            if let Some(list) = list_held(view) {
                list.more(cx);
            }
        });
        let names = (self.more, self.named);
        let more = design::show_more(held.further(), names, look.ladder, look.theme, more);
        div()
            .flex()
            .flex_col()
            .child(self.walked(stand, pieces, held.goes_on(), look, cx))
            .children(more)
            .into_any_element()
    }

    /// The rows, walked by the arrow keys from where the list stands. Where heads part them, no line
    /// does.
    fn walked(
        &self,
        stand: &Stand,
        pieces: Vec<Piece>,
        goes_on: bool,
        look: Look,
        cx: &mut Context<Triggers>,
    ) -> Stateful<Div> {
        let (ladder, theme) = (look.ladder, look.theme);
        let stands = self.stands;
        let moved = cx.processor(move |view: &mut Triggers, stand: Stand, _, cx| {
            *stands(view) = stand;
            cx.notify();
        });
        let is_parted = pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Between(_)));
        let mut held = Vec::new();
        let mut drawn = Vec::new();
        for piece in pieces {
            let row = match piece {
                Piece::Row(row) => row,
                Piece::Between(element) => {
                    drawn.push(Piece::Between(element));
                    continue;
                }
            };
            let title = div()
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .child(row.title.clone());
            let about = row.about.iter().map(|about| {
                let said = about.said.clone();
                let line = match about.tone {
                    Tone::Plain => div().text_type(ladder.secondary).child(said),
                    Tone::Quiet | Tone::Bad => design::row_caption(said, ladder, theme),
                };
                line.text_color(ink(about.tone, theme))
            });
            let words = design::row_words(title).children(about);
            let heard = row.about.iter().map(|about| about.said.clone());
            let heard = design::heard(std::iter::once(row.title).chain(heard));
            let element = design::row(SharedString::from(row.id.clone()), ladder, theme)
                .when(!row.about.is_empty(), |row| row.min_h(ladder.row_tall))
                .when(is_parted, |row| row.border_b_0())
                .aria_label(heard)
                .when_some(row.address, |element, address| element.resource(address))
                .when(row.is_open, |element| element.bg(theme.sidebar_raised))
                .child(words);
            let presses = Presses::of(row.id);
            held.push(match row.press {
                Some(press) => presses.press(press),
                None => presses.idle(),
            });
            drawn.push(Piece::Row((element, row.is_open)));
        }
        let list = design::options(self.id, self.named, stand, held, moved);
        let (list, made) = design::partly(list, goes_on);
        let mut rows = 0;
        let drawn = drawn.into_iter().map(|piece| match piece {
            Piece::Between(element) => element,
            Piece::Row((element, is_open)) => {
                let at = rows;
                rows += 1;
                let element = element.when(made.is_lit(at), |element| element.bg(theme.hover));
                made.option(at, element, is_open).into_any_element()
            }
        });
        list.flex().flex_col().children(drawn)
    }
}
