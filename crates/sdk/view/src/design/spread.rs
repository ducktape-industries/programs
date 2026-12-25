//! How a row of places shares the room it has, every one of them in it however many stand there:
//! whole while they fit, then closer, then held like a hand of cards, where the picked one stands
//! whole, the few beside it stay open and the rest are thin edges.
use super::rem;
use crate::Rems;

const OPEN_REACH: f32 = 4.5;
const CLOSED: Rems = rem(1.);
const CLOSED_AT_MOST: f32 = 1. / 3.;
const THIN_AT_LEAST: f32 = 0.6;

/// A place that stands whole: how wide it is, and how far from the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    pub wide: Rems,
    pub apart: Rems,
}

/// Where each place of a row stands and how wide it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    places: Vec<f32>,
    apart: f32,
}

impl Spread {
    pub fn whole(count: usize, whole: Whole) -> Self {
        Self {
            places: vec![(whole.wide + whole.apart).0; count],
            apart: whole.apart.0,
        }
    }

    pub(super) fn held(
        count: usize,
        at: usize,
        whole: Whole,
        room: Rems,
        pressed: Option<f32>,
    ) -> Self {
        let (many, wide, room) = (count as f32, whole.wide.0, room.0);
        let closed = CLOSED.0.min(room / many * CLOSED_AT_MOST);
        let between = (many - 1.).max(1.);
        let apart = ((room - many * wide) / between).max(closed);
        let apart = Rems(apart.min(whole.apart.0));
        let all_fit_whole = many * wide + between * closed <= room;
        if all_fit_whole | (count == 1) {
            let wide = Rems(wide.min(room));
            return Self::whole(count, Whole { wide, apart });
        }
        let apart = apart.0;
        let (total, before, after) = (room + apart, at as f32, many - 1. - at as f32);
        let full = (wide + apart).min(total);
        let share = total / many;
        let thin = share.min((total - full) / between) * THIN_AT_LEAST;
        let hand = pressed.map_or((before + 0.5) * share, |pressed| pressed * total);
        let left = (hand - full / 2.)
            .max((before * thin).max(total - full - after * full))
            .min((before * full).min(total - full - after * thin));
        let mut places = beside(at, left, full, thin);
        places.reverse();
        places.push(full);
        places.extend(beside(count - 1 - at, total - full - left, full, thin));
        Self { places, apart }
    }

    pub fn wide(&self, place: usize) -> Rems {
        Rems(self.places[place] - self.apart)
    }

    pub fn middle(&self, place: usize) -> Rems {
        let before: f32 = self.places[..place].iter().sum();
        Rems(before + (self.places[place] - self.apart) / 2.)
    }

    pub fn across(&self) -> Rems {
        Rems(self.places.iter().sum::<f32>() - self.apart)
    }

    pub(super) fn apart(&self) -> Rems {
        Rems(self.apart)
    }

    pub(super) fn stands_at(&self, place: usize) -> f32 {
        (self.middle(place).0 + self.apart / 2.) / (self.across().0 + self.apart)
    }
}

fn opens(away: usize) -> f32 {
    let turned = (away as f32 / OPEN_REACH).min(1.);
    (1. + (turned * std::f32::consts::PI).cos()) / 2.
}

fn beside(count: usize, room: f32, full: f32, thin: f32) -> Vec<f32> {
    let opened: f32 = (1..=count).map(opens).sum();
    let many = count as f32;
    let shared = (room - full * opened) / (many - opened);
    let (thin, opening_adds) = match shared >= thin {
        true => (shared, full - shared),
        false => (thin, (room - many * thin) / opened),
    };
    (1..=count)
        .map(|away| thin + opening_adds * opens(away))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Whole = Whole {
        wide: rem(26.),
        apart: rem(4.),
    };
    const A_PHONE: Rems = rem(310.);

    fn held(count: usize, at: usize, room: Rems) -> Spread {
        Spread::held(count, at, CARD, room, None)
    }

    fn drawn(spread: &Spread) -> Vec<(f32, f32)> {
        let ends = |place: usize| {
            let (middle, wide) = (spread.middle(place).0, spread.wide(place).0);
            (middle - wide / 2., middle + wide / 2.)
        };
        (0..spread.places.len()).map(ends).collect()
    }

    fn px(rems: Rems) -> f32 {
        (f64::from(rems.0) * super::super::ROOT) as f32
    }

    #[test]
    fn however_many_stand_there_every_one_is_seen_and_none_leaves_the_room() {
        for room in [rem(166.), A_PHONE, rem(407.), rem(1200.)] {
            for count in (1..=60).chain([100, 250, 1_000]) {
                for at in (0..count).step_by(count / 50 + 1).chain([count - 1]) {
                    for pressed in [None, Some(0.), Some(0.37), Some(1.)] {
                        let spread = Spread::held(count, at, CARD, room, pressed);
                        let case = format!("{at} of {count} in {room:?}, pressed {pressed:?}");
                        assert!(px(spread.across()) <= px(room) + 0.1, "{case}");
                        let drawn = drawn(&spread);
                        assert!(drawn[0].0 >= -1e-3, "{case}");
                        assert!(drawn.iter().all(|(from, to)| to > from), "{case}");
                        assert!(drawn.windows(2).all(|two| two[0].1 < two[1].0), "{case}");
                        assert!((px(spread.wide(at)) - 26.).abs() < 1e-2, "{case}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_place_a_hand_is_over_is_the_one_drawn_under_it() {
        for count in 1..=200 {
            for at in 0..count {
                let spread = held(count, at, A_PHONE);
                let hand = (at as f32 + 0.5) / count as f32 * spread.across().0;
                let (from, to) = drawn(&spread)[at];
                assert!((from..=to).contains(&hand), "{at} of {count}");
            }
        }
    }

    #[test]
    fn a_place_pressed_opens_where_it_stood() {
        for picked in [0, 7, 24, 48] {
            let before = held(49, picked, A_PHONE);
            for pressed in 0..49 {
                let stood = before.stands_at(pressed);
                let after = Spread::held(49, pressed, CARD, A_PHONE, Some(stood));
                let (from, to) = drawn(&after)[pressed];
                let hand = before.middle(pressed).0;
                assert!((from..=to).contains(&hand), "{pressed} after {picked}");
            }
        }
    }

    #[test]
    fn places_stand_whole_while_they_fit_and_close_up_before_any_is_covered() {
        let widths = |count: usize| {
            let spread = held(count, 0, A_PHONE);
            (px(spread.wide(count - 1)).round(), px(spread.apart()))
        };
        assert_eq!(widths(5), (26., 4.));
        assert_eq!(widths(10), (26., 4.));
        let (wide, apart) = widths(11);
        assert_eq!(wide, 26.);
        assert!((apart - 2.4).abs() < 1e-3, "{apart}");
        assert!(widths(12).0 < 26.);
    }

    #[test]
    fn the_two_beside_the_picked_one_stay_open_among_forty_nine() {
        let spread = held(49, 24, A_PHONE);
        let wide = |place: usize| px(spread.wide(place));
        assert!(wide(23) > 22., "{}", wide(23));
        assert!(wide(22) > 16., "{}", wide(22));
        assert!(wide(10) < 4., "{}", wide(10));
        assert_eq!([wide(22), wide(23)], [wide(26), wide(25)]);
    }
}
