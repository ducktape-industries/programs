//! How a link's card comes in under a message that just arrived: a line draws along its top, the box
//! opens under it, and its words follow one after another.
use super::{ARRIVE, CHANGE, HAIRLINE, Ladder, TITLE_GAP, Type, arrives_from, space};
use crate::motion::{Enter, Motion, Pose, Timing};
use crate::prelude::*;
use crate::{Div, Rems, Stateful, StyleRefinement};
use gpui::relative;

const OPENS_MS: u32 = 420;
const DRAWS_MS: u32 = 175;
const WORDS_AFTER_MS: u32 = 130;
const BETWEEN_WORDS_MS: u32 = 70;
const WORDS_RISE: f32 = 6.;
const LINE_OF_A_SIZE: f32 = 1.7;

fn once_the_row_stands(style: StyleRefinement, duration_ms: u32) -> Motion {
    Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(style),
                ..Default::default()
            },
            timing: Timing {
                duration_ms,
                delay_ms: ARRIVE.duration_ms,
                ..CHANGE
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn words_in_turn(turn: u32, words: impl IntoElement) -> Stateful<Div> {
    let mut motion = arrives_from(WORDS_RISE);
    if let Some(enter) = motion.enter.as_mut() {
        enter.timing.delay_ms = ARRIVE.duration_ms + WORDS_AFTER_MS + BETWEEN_WORDS_MS * turn;
    }
    div()
        .id(("words", u64::from(turn)))
        .min_w_0()
        .motion(motion)
        .child(words)
}

pub(super) fn head_tallest(ladder: &Ladder) -> Rems {
    let line = |words: Type| words.line.unwrap_or(words.size * LINE_OF_A_SIZE);
    let caption = line(ladder.secondary).0;
    let standing = line(ladder.secondary).0.max(ladder.avatar_inline.side.0);
    let words = line(ladder.body) + TITLE_GAP + Rems(caption.max(standing));
    Rems(words.0.max(ladder.hit.0)) + space::XS * 2.
}

#[derive(IntoElement)]
pub(super) struct Unfolds<F>
where
    F: FnOnce(&mut App) -> Stateful<Div> + 'static,
{
    pub(super) card: F,
    pub(super) opens_to: Option<Rems>,
    pub(super) line: Hsla,
}

impl<F> RenderOnce for Unfolds<F>
where
    F: FnOnce(&mut App) -> Stateful<Div> + 'static,
{
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let card = (self.card)(cx);
        let holds = div().id("unfolds").relative().w_full().child(card);
        let Some(tallest) = self.opens_to else {
            return holds;
        };
        let tallest = tallest.to_pixels(window.rem_size()) + HAIRLINE * 2.;
        let shut = StyleRefinement::default().max_h(px(0.));
        let undrawn = StyleRefinement::default().w(relative(0.));
        let lit = StyleRefinement::default().opacity(1.);
        let line = div()
            .id("line")
            .w_full()
            .h_full()
            .bg(self.line)
            .motion(once_the_row_stands(undrawn, DRAWS_MS));
        let line = div()
            .id("lit")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(HAIRLINE)
            .opacity(0.)
            .motion(once_the_row_stands(lit, OPENS_MS))
            .child(line);
        holds
            .overflow_hidden()
            .max_h(tallest)
            .motion(once_the_row_stands(shut, OPENS_MS))
            .child(line)
    }
}
