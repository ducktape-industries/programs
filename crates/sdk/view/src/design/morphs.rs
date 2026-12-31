//! Words that become one another on a button: the letters they start with alike stand, and the rest
//! of one goes up as the rest of the next comes from under it. A word a press is answered with stands
//! a moment and gives way to the button's own by itself.
//!
//! The button grows as the letters come by an unseen copy of them that grows to their size, so what
//! moves the words is the button's own layout. A `moves` on them would take them alone wherever the
//! button is laid next, and they would run after it over what stands between.
use super::answers::{Answered, GOES, STANDS_MS, passes};
use super::progress::spinner_toned;
use super::{
    CHANGE, CROSS_IN, CROSS_OUT, comes_from, eases, fades_from, joins, rem, space, swells,
};
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Hsla, Rems, Stateful, px};
use gpui::StyleRefinement;
use std::cmp::Ordering;

const RISE: f32 = 9.;
const CHECK_EMS: f32 = 2.;
const CLOSED: Rems = rem(0.1);
const WIDEST: Rems = rem(320.);

pub(super) fn stem<'a>(words: impl IntoIterator<Item = &'a str>) -> usize {
    let mut words = words.into_iter();
    let Some(first) = words.next() else {
        return 0;
    };
    let shared = words.fold(first, |stem, word| {
        let same = stem.char_indices().zip(word.chars());
        let end = same
            .take_while(|((_, one), other)| one == other)
            .last()
            .map_or(0, |((at, letter), _)| at + letter.len_utf8());
        &stem[..end]
    });
    match shared.chars().count() < 2 {
        true => 0,
        false => shared.len(),
    }
}

pub fn said_in_turn(words: [&'static str; 2], busy: bool, size: Rems, tone: Hsla) -> Div {
    let at = usize::from(busy);
    let mark = busy.then(|| spinner_toned("busy", words[at], tone));
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(morphed(&words, at, stem(words), size))
        .child(room_beside(mark))
}

#[expect(
    clippy::disallowed_methods,
    reason = "the room of a word closes with the size of its letters, down to none"
)]
pub(super) fn morphed(words: &[&str], at: usize, stem: usize, size: Rems) -> Stateful<Div> {
    let stands = words[at][..stem].to_owned();
    let ends = words.iter().enumerate().map(|(turn, word)| {
        let (away, opacity, timing) = match turn.cmp(&at) {
            Ordering::Less => (-RISE, 0., CROSS_OUT),
            Ordering::Equal => (0., 1., CROSS_IN),
            Ordering::Greater => (RISE, 0., CROSS_OUT),
        };
        div()
            .id(("ends", turn))
            .map(|end| match turn == at {
                true => end.relative(),
                false => end.absolute().left_0(),
            })
            .w_0()
            .top(px(away))
            .opacity(opacity)
            .motion(eases(timing))
            .child(word[stem..].to_owned())
    });
    let rooms = words.iter().enumerate().map(|(turn, word)| {
        let (size, most) = match turn == at {
            true => (size, WIDEST),
            false => (CLOSED, Rems(0.)),
        };
        div()
            .id(("room", turn))
            .flex_none()
            .h_0()
            .overflow_hidden()
            .invisible()
            .text_size(size)
            .max_w(most)
            .motion(eases(CHANGE))
            .child(word[stem..].to_owned())
    });
    div()
        .id("morphed")
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(stands)
        .child(div().relative().flex().children(ends).children(rooms))
}

pub(super) fn with_busy_mark(
    words: AnyElement,
    busy: bool,
    turns: bool,
    label: &SharedString,
    tone: Hsla,
) -> (AnyElement, Option<Stateful<Div>>) {
    let mark = busy.then(|| spinner_toned("busy", label.clone(), tone));
    if turns {
        return (words, Some(room_beside(mark)));
    }
    let Some(mark) = mark else {
        return (words, None);
    };
    let over = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(mark);
    let kept = div().min_w_0().invisible().child(words);
    let words = div().relative().min_w_0().child(kept).child(over);
    (words.into_any_element(), None)
}

fn room_beside(mark: Option<Stateful<Div>>) -> Stateful<Div> {
    let (wide, closes_up) = match mark.is_some() {
        true => (rem(::design::height::ICON), Rems(0.)),
        false => (Rems(0.), -space::SM),
    };
    let room = div()
        .id("busy-room")
        .flex_none()
        .overflow_hidden()
        .w(wide)
        .ml(closes_up)
        .motion(eases(CHANGE));
    room.children(mark)
}

/// How the rest of a word stands: as wide as its letters at most, so what stands beside it closes up
/// as it goes.
#[derive(Clone, Copy)]
struct End {
    ems: f32,
    opacity: f32,
    top: f32,
}

const ABOVE: End = End {
    ems: 0.,
    opacity: 0.,
    top: -RISE,
};
const BELOW: End = End { top: RISE, ..ABOVE };

impl End {
    fn of(word: &str, beside: f32) -> Self {
        Self {
            ems: word.chars().count() as f32 + beside,
            opacity: 1.,
            top: 0.,
        }
    }

    fn pose(self) -> Pose {
        let mut style = StyleRefinement {
            opacity: Some(self.opacity),
            ..Default::default()
        };
        style.max_size.width = Some(rems(self.ems).into());
        style.inset.top = Some(px(self.top).into());
        Pose {
            style: Some(style),
            ..Default::default()
        }
    }

    fn stands(self, end: Stateful<Div>) -> Stateful<Div> {
        end.relative()
            .flex()
            .items_center()
            .gap(space::XS)
            .max_w(rems(self.ems))
            .opacity(self.opacity)
            .top(px(self.top))
    }

    fn arrives(self, id: impl Into<ElementId>, from: End, timing: Timing) -> Stateful<Div> {
        let end = div().id(id).motion(comes_from(from.pose(), timing));
        self.stands(end)
    }
}

fn once_said(timing: Timing) -> Timing {
    Timing {
        delay_ms: STANDS_MS + timing.delay_ms,
        ..timing
    }
}

pub(super) fn said_and_back(label: &str, said: &str, answered: Answered, theme: &Theme) -> Div {
    let (times, tone) = (answered.times, answered.tone(theme));
    let mark = answered.mark(rem(::design::height::ICON), theme);
    let stem = stem([label, said]);
    let (alike, own, other) = (&label[..stem], &label[stem..], &said[stem..]);
    let (own_stands, other_stands) = (End::of(own, 0.), End::of(other, CHECK_EMS));
    let alike = div()
        .relative()
        .child(
            div()
                .id(("alike", times))
                .motion(joins(fades_from(0., GOES)))
                .child(alike.to_owned()),
        )
        .child(
            div()
                .id(("alike-said", times))
                .absolute()
                .top_0()
                .left_0()
                .opacity(0.)
                .text_color(tone)
                .motion(joins(fades_from(1., GOES)))
                .child(alike.to_owned()),
        );
    let goes = joins(comes_from(own_stands.pose(), CROSS_OUT));
    let goes = ABOVE
        .stands(div().id(("goes", times)).motion(goes))
        .text_color(tone)
        .child(own.to_owned());
    let comes = other_stands
        .arrives("comes", BELOW, CROSS_IN)
        .text_color(tone)
        .child(other.to_owned())
        .child(div().id("check").motion(swells()).child(mark));
    let leaves = comes_from(other_stands.pose(), once_said(CROSS_OUT));
    let answer = passes(("said", times), said.to_owned().into(), leaves);
    let answer = BELOW.stands(answer).child(comes);
    let returns = joins(comes_from(ABOVE.pose(), once_said(CROSS_IN)));
    let returns = own_stands
        .stands(div().id(("returns", times)).motion(returns))
        .child(own.to_owned());
    div()
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(alike)
        .child(goes)
        .child(answer)
        .child(returns)
}
