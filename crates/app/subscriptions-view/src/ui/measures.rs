//! The sizes Now is drawn at: in a window, and under a finger or in a pane too narrow for an agent's
//! hands to stand beside its words.
use view::Rems;
use view::design::{Type, Whole, rem};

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

pub(super) fn is_narrow(width: view::Pixels, rem_size: view::Pixels) -> bool {
    width / rem_size < NARROW_BELOW.0
}

fn across(width: view::Pixels, rem_size: view::Pixels) -> f64 {
    f64::from(width / rem_size / rem(1.).0)
}

pub(super) fn cards_and_their_words_across(cards: Rems) -> Rems {
    Rems(cards.0.max(A_HAND_AT_LEAST.0))
}

impl Measures {
    pub(super) fn of(is_touch: bool, is_narrow: bool) -> Self {
        let small = match is_touch {
            true => Type::lined(13., 18.),
            false => Type::lined(12., 16.),
        };
        let side = match is_touch {
            true => 16.,
            false => 24.,
        };
        match is_touch | is_narrow {
            true => Self {
                is_narrow: true,
                side,
                first_above: 6.,
                above: 12.,
                face: 48.,
                beside: 12.,
                head: 24.,
                name: Type::lined(16., 24.),
                small,
                title: Type::lined(17., 24.),
                card: 26.,
                laid: Type::lined(16., 22.),
                rest_above: 12.,
                rest_face: 36.,
                rest_name: Type::lined(15., 20.),
                rest_words: Type::lined(15., 21.),
                sleepers_apart: 9.,
                asleep_words: Type::lined(16., 24.),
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
                name: Type::lined(15., 20.),
                small,
                title: Type::lined(17., 22.),
                card: 24.,
                laid: Type::lined(15., 20.),
                rest_above: 8.,
                rest_face: 32.,
                rest_name: Type::lined(13., 20.),
                rest_words: Type::lined(13., 19.),
                sleepers_apart: 10.,
                asleep_words: Type::lined(16., 22.),
                asleep_lines: 3,
            },
        }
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
    use view::px;

    #[test]
    fn six_asleep_stand_in_half_a_window_and_across_a_phone() {
        let root = px(13.);
        assert_eq!(Measures::of(false, false).sleepers(px(862.), root), 6);
        assert_eq!(Measures::of(true, true).sleepers(px(390.), root), 6);
    }

    #[test]
    fn the_cards_have_a_phones_width_beside_the_face_and_half_a_window() {
        let root = px(13.);
        let phone = Measures::of(true, true);
        let window = Measures::of(false, false);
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
