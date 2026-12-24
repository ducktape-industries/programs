//! Words that become one another on a button: the letters they start with alike stand, and the rest
//! of one goes up as the rest of the next comes from under it.
use super::{CHANGE, CROSS_IN, CROSS_OUT, eases};
use crate::motion::Motion;
use crate::prelude::*;
use crate::{Div, Stateful, px};
use std::cmp::Ordering;

const RISE: f32 = 9.;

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
