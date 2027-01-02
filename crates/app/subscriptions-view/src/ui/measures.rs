//! The sizes Now is drawn at: in a window, and under a finger or in a pane too narrow for an agent's
//! hands to stand beside its words.
use view::Rems;
use view::design::{Ladder, Type, Whole, rem, width};

const NARROW_BELOW: Rems = rem(560.);

pub(super) const CARD_TALL: f64 = 32.;
pub(super) const CARD_LAID: f64 = 22.;
const CARDS_APART: f64 = 4.;
pub(super) const LAID_APART: f64 = 4.;
pub(super) const CARD_RISES: f64 = 6.;
pub(super) const UNDER_THE_CARDS: f64 = 22.;
pub(super) const SLEEPER: f64 = 52.;
const A_HAND_AT_LEAST: Rems = rem(166.);

#[derive(Clone, Copy)]
pub(super) struct Measures {
    pub(super) is_narrow: bool,
    pub(super) side: f64,
    pub(super) first_above: f64,
    pub(super) above: f64,
    pub(super) face: f64,
    pub(super) beside: f64,
    pub(super) head: f64,
    pub(super) name: Type,
    pub(super) small: Type,
    pub(super) title: Type,
    card: f64,
    pub(super) laid: Type,
    pub(super) rest_above: f64,
    pub(super) rest_face: f64,
    pub(super) rest_name: Type,
    pub(super) rest_words: Type,
    pub(super) sleepers_apart: f64,
    pub(super) asleep_words: Type,
    pub(super) asleep_lines: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Shape {
    Slim,
    Narrow,
    #[default]
    Wide,
}

impl Shape {
    pub(super) fn at(width: view::Pixels, rem_size: view::Pixels, touch: bool) -> Self {
        let room = width / rem_size;
        if touch {
            Self::Narrow
        } else if room < rem(width::PHONE).0 {
            Self::Slim
        } else if room < NARROW_BELOW.0 {
            Self::Narrow
        } else {
            Self::Wide
        }
    }
}

fn across(width: view::Pixels, rem_size: view::Pixels) -> f64 {
    f64::from(width / rem_size / rem(1.).0)
}

pub(super) fn cards_and_their_words_across(cards: Rems) -> Rems {
    Rems(cards.0.max(A_HAND_AT_LEAST.0))
}

impl Measures {
    pub(super) fn of(ladder: &Ladder, is_narrow: bool) -> Self {
        let Ladder {
            body, secondary, ..
        } = *ladder;
        let (side, title) = match ladder.touch {
            true => (16., ladder.title),
            false => (24., body),
        };
        match ladder.touch | is_narrow {
            true => Self {
                is_narrow: true,
                side,
                first_above: 6.,
                above: 12.,
                face: 48.,
                beside: 12.,
                head: 24.,
                name: body,
                small: secondary,
                title,
                card: 26.,
                laid: body,
                rest_above: 12.,
                rest_face: 36.,
                rest_name: body,
                rest_words: body,
                sleepers_apart: 9.,
                asleep_words: body,
                asleep_lines: 4,
            },
            false => Self {
                is_narrow: false,
                side,
                first_above: 12.,
                above: 10.,
                face: 52.,
                beside: 16.,
                head: 20.,
                name: body,
                small: secondary,
                title,
                card: 24.,
                laid: body,
                rest_above: 8.,
                rest_face: 32.,
                rest_name: body,
                rest_words: body,
                sleepers_apart: 10.,
                asleep_words: body,
                asleep_lines: 3,
            },
        }
    }

    pub(super) fn three_recent_rows(&self) -> Rems {
        let words = self.rest_name.line_h() + self.rest_words.line_h();
        let row = words.0.max(rem(self.rest_face).0) + rem(self.rest_above * 2.).0;
        Rems(row * 3.)
    }

    pub(super) fn card(&self) -> Whole {
        Whole {
            wide: rem(self.card),
            apart: rem(CARDS_APART),
        }
    }

    pub(super) fn cards_room(
        &self,
        width: view::Pixels,
        rem_size: view::Pixels,
        most: usize,
    ) -> Rems {
        let across = across(width, rem_size) - 2. * self.side;
        let room = match self.is_narrow {
            true => across - self.face - self.beside,
            false => across / 2.,
        };
        let all_whole = most as f64 * (self.card + CARDS_APART) - CARDS_APART;
        rem(room.min(all_whole).max(0.))
    }

    pub(super) fn sleepers(&self, width: view::Pixels, rem_size: view::Pixels) -> usize {
        let across = across(width, rem_size);
        let room = match self.is_narrow {
            true => across - 2. * self.side,
            false => across / 2. - self.side,
        };
        let fit = (room + self.sleepers_apart) / (SLEEPER + self.sleepers_apart);
        (fit as usize).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use view::design::{POINTER, TOUCH};
    use view::px;

    #[test]
    fn the_two_edges_follow_text_size_and_never_turn_a_phone_into_a_sidebar() {
        for scale in [1., 2.] {
            let at = |width, touch| Shape::at(px(width * scale), px(13. * scale), touch);
            assert!(at(319., false) == Shape::Slim);
            assert!(at(320., false) == Shape::Narrow);
            assert!(at(559., false) == Shape::Narrow);
            assert!(at(560., false) == Shape::Wide);
            assert!(at(200., true) == Shape::Narrow);
            assert!(at(560., true) == Shape::Narrow);
        }
    }

    #[test]
    fn six_asleep_stand_in_half_a_window_and_across_a_phone() {
        let root = px(13.);
        assert_eq!(Measures::of(&POINTER, false).sleepers(px(862.), root), 6);
        assert_eq!(Measures::of(&TOUCH, true).sleepers(px(390.), root), 6);
    }

    #[test]
    fn the_cards_have_a_phones_width_beside_the_face_and_half_a_window() {
        let root = px(13.);
        let phone = Measures::of(&TOUCH, true);
        let window = Measures::of(&POINTER, false);
        let near = |room: Rems, px: f64| (room.0 - rem(px).0).abs() < 1e-4;
        assert!(near(phone.cards_room(px(402.), root, 49), 310.));
        assert!(near(window.cards_room(px(862.), root, 49), 407.));
        assert!(near(window.cards_room(px(862.), root, 5), 136.));
        assert_eq!(
            cards_and_their_words_across(window.cards_room(px(862.), root, 5)),
            rem(166.)
        );
    }
}
