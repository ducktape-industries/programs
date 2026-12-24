//! Words that become one another on a button: the letters they start with alike stand, and the rest
//! of one goes up as the rest of the next comes from under it. A word a press is answered with stands
//! a moment and gives way to the button's own by itself.
use super::answers::{GOES, STANDS_MS, done_check, passes};
use super::{CHANGE, CROSS_IN, CROSS_OUT, comes_from, eases, fades_from, joins, space, swells};
use crate::motion::{Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Stateful, px};
use gpui::StyleRefinement;
use std::cmp::Ordering;

const RISE: f32 = 9.;
const CHECK_EMS: f32 = 2.;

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

pub fn said_in_turn(words: &[&str], at: usize) -> Stateful<Div> {
    morphed(words, at, stem(words.iter().copied()))
}

pub(super) fn morphed(words: &[&str], at: usize, stem: usize) -> Stateful<Div> {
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
            .top(px(away))
            .opacity(opacity)
            .motion(eases(timing))
            .child(word[stem..].to_owned())
    });
    let stays = Motion {
        layout: Some(CHANGE),
        ..Default::default()
    };
    div()
        .id("morphed")
        .flex()
        .items_center()
        .whitespace_nowrap()
        .motion(stays)
        .child(stands)
        .child(div().relative().flex().children(ends))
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

pub(super) fn said_and_back(label: &str, said: &str, times: u64, theme: &Theme) -> Div {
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
                .text_color(theme.success)
                .motion(joins(fades_from(1., GOES)))
                .child(alike.to_owned()),
        );
    let goes = joins(comes_from(own_stands.pose(), CROSS_OUT));
    let goes = ABOVE
        .stands(div().id(("goes", times)).motion(goes))
        .text_color(theme.success)
        .child(own.to_owned());
    let comes = other_stands
        .arrives("comes", BELOW, CROSS_IN)
        .text_color(theme.success)
        .child(other.to_owned())
        .child(div().id("check").motion(swells()).child(done_check(theme)));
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
