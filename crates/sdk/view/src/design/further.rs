//! What stands under the rows of a listing that goes on: the press that reads its next page, busy
//! while the page comes, and why it did not come in the press's place, with Try again.
use super::{Kind, Ladder, button, refused, sentence, space};
use crate::host::Error;
use crate::prelude::*;
use crate::{Div, Stateful};

const SHOW_MORE: Words = Words::new("Show more", "더 보기");
const SHOW_EARLIER: Words = Words::new("Show earlier", "이전 항목 보기");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Further<'a> {
    Ended,
    Offered,
    Reading,
    Refused(&'a Error),
}

impl<'a> Further<'a> {
    pub fn of(goes_on: bool, is_reading: bool, refused: Option<&'a Error>) -> Self {
        match (goes_on, is_reading, refused) {
            (false, ..) => Self::Ended,
            (_, true, _) => Self::Reading,
            (_, _, Some(refusal)) => Self::Refused(refusal),
            (_, _, None) => Self::Offered,
        }
    }
}

pub fn show_more(
    further: Further<'_>,
    named: (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Stateful<Div>> {
    reads_on(further, SHOW_MORE, named, ladder, theme, press)
}

pub fn show_earlier(
    further: Further<'_>,
    named: (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Stateful<Div>> {
    reads_on(further, SHOW_EARLIER, named, ladder, theme, press)
}

fn reads_on(
    further: Further<'_>,
    verb: Words,
    (id, of): (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Stateful<Div>> {
    let is_reading = match further {
        Further::Ended => return None,
        Further::Refused(why) => return Some(refused(id, sentence(why), ladder, theme, press)),
        Further::Offered => false,
        Further::Reading => true,
    };
    let more = button(id.to_owned(), verb, ladder, theme, press)
        .named(says!(format!("{verb} {of}"), format!("{of} {verb}")))
        .kind(Kind::Outline)
        .small()
        .busy(is_reading);
    Some(
        div()
            .id(format!("{id}-row"))
            .px(space::BLOCK)
            .py(space::XS)
            .child(more),
    )
}
