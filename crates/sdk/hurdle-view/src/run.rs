//! One round: a duck runs on a field that comes at it ever faster, and a press jumps the cattails.
//! The same seed and the same presses play the same round. Every distance is counted from the duck.
use std::collections::VecDeque;
use std::f32::consts::PI;

use crate::shapes::{CATTAIL, CATTAILS, Drawing, FLIES, LIES, RUNS, STANDS, STUMBLES, Wind};

/// How long a step is, in milliseconds: the clock's period while a round moves.
pub const STEP_MS: i64 = 16;

const PLANTED_AHEAD_PAST_THE_WIDEST_PANE: f32 = 2400.;
const BEHIND_EVERY_PANE: f32 = 240.;
const FIRST_IN_SIGHT_ON_THE_NARROWEST_PANE: f32 = 230.;

/// The field's pace in px a step: at the start, what each step adds, and at most.
const PACE: f32 = 3.1;
const PACE_UP: f32 = 0.0004;
const PACE_MOST: f32 = 4.6;

const SHARE_OF_ITS_PACE_IT_SETS_OFF_WITH: f32 = 0.3;
const STEPS_TO_ITS_WHOLE_PACE: f32 = 30.;

/// A jump: how high, and how many steps from the ground to the ground.
pub const JUMP: f32 = 74.;
const JUMP_STEPS: u32 = 50;

/// The steps between one hurdle and the next: at least a jump and time to see the next one.
const APART_LEAST: u32 = JUMP_STEPS + 30;
const APART_SPREAD: u32 = 32;

/// How long the duck takes to lie down. A press meant for the jump it missed lands in here.
const FALL_STEPS: u32 = 26;
const STEPS_TO_THE_GROUND_ONCE_CAUGHT: u32 = 14;

/// How many milliseconds of running count one.
const COUNT_MS: u32 = 45;

/// What stands in the duck's way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cattails {
    One,
    Two,
}

impl Cattails {
    pub fn drawing(self) -> &'static Drawing {
        match self {
            Self::One => &CATTAIL,
            Self::Two => &CATTAILS,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Hurdle {
    from_where_the_round_began: f32,
    cattails: Cattails,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Before the first press.
    Ready,
    Running,
    /// It met a hurdle, this many steps ago.
    Falling(u32),
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    stands: Stands,
    steps: u32,
    /// How far the field has gone by.
    gone: f32,
    /// Steps since the duck left the ground.
    aloft: Option<u32>,
    height_when_caught: f32,
    hurdles: VecDeque<Hurdle>,
    planted: f32,
    seed: u64,
}

impl Round {
    pub fn new() -> Self {
        let the_first_of_every_course = Hurdle {
            from_where_the_round_began: FIRST_IN_SIGHT_ON_THE_NARROWEST_PANE,
            cattails: Cattails::Two,
        };
        Self {
            stands: Stands::Ready,
            steps: 0,
            gone: 0.,
            aloft: None,
            height_when_caught: 0.,
            planted: the_first_of_every_course.from_where_the_round_began,
            hurdles: VecDeque::from([the_first_of_every_course]),
            seed: 0,
        }
    }

    pub fn lay_the_course(&mut self, seed: u64) {
        if self.stands == Stands::Ready {
            self.seed = seed;
            self.plant();
        }
    }

    pub fn stands(&self) -> Stands {
        self.stands
    }

    /// Whether anything moves: the clock is followed while it does and at no other time.
    pub fn moves(&self) -> bool {
        matches!(self.stands, Stands::Running | Stands::Falling(_))
    }

    pub fn count(&self) -> u32 {
        self.steps * STEP_MS as u32 / COUNT_MS
    }

    pub fn gone(&self) -> f32 {
        self.gone
    }

    pub fn share_of_a_jump_flown(&self) -> Option<f32> {
        self.aloft.map(|steps| steps as f32 / JUMP_STEPS as f32)
    }

    pub fn is_dropping(&self) -> bool {
        matches!(self.stands, Stands::Falling(steps) if steps < STEPS_TO_THE_GROUND_ONCE_CAUGHT)
    }

    /// How high the duck's feet are.
    pub fn height(&self) -> f32 {
        match self.stands {
            Stands::Falling(steps) => {
                let fallen = steps as f32 / STEPS_TO_THE_GROUND_ONCE_CAUGHT as f32;
                (self.height_when_caught * (1. - fallen * fallen)).max(0.)
            }
            _ => (self.share_of_a_jump_flown()).map_or(0., |flown| JUMP * (PI * flown).sin()),
        }
    }

    pub fn hurdles_by_how_far_ahead_they_are(&self) -> impl Iterator<Item = (f32, Cattails)> {
        (self.hurdles.iter()).map(|hurdle| {
            (
                hurdle.from_where_the_round_began - self.gone,
                hurdle.cattails,
            )
        })
    }

    /// The one thing a person does: it starts a round, jumps in one, and starts the next.
    pub fn press(&mut self) {
        match self.stands {
            Stands::Ready => self.stands = Stands::Running,
            Stands::Over => {
                let seed = self.seed;
                *self = Self::new();
                self.lay_the_course(seed);
                self.stands = Stands::Running;
            }
            Stands::Running if self.aloft.is_none() => self.aloft = Some(0),
            Stands::Running | Stands::Falling(_) => {}
        }
    }

    pub fn step(&mut self) {
        match self.stands {
            Stands::Running => self.run(),
            Stands::Falling(steps) if steps >= FALL_STEPS => self.stands = Stands::Over,
            Stands::Falling(steps) => self.stands = Stands::Falling(steps + 1),
            Stands::Ready | Stands::Over => {}
        }
    }

    fn run(&mut self) {
        self.steps += 1;
        self.gone += self.pace();
        self.aloft = self.landing();
        while (self.hurdles_by_how_far_ahead_they_are().next())
            .is_some_and(|(ahead, _)| ahead < -BEHIND_EVERY_PANE)
        {
            self.hurdles.pop_front();
        }
        self.plant();
        if self.meets() {
            self.height_when_caught = self.height();
            self.aloft = None;
            self.stands = Stands::Falling(0);
        }
    }

    fn landing(&self) -> Option<u32> {
        self.aloft
            .map(|steps| steps + 1)
            .filter(|steps| *steps < JUMP_STEPS)
    }

    fn pace(&self) -> f32 {
        const FROM: f32 = SHARE_OF_ITS_PACE_IT_SETS_OFF_WITH;
        let share = FROM + (1. - FROM) * self.steps as f32 / STEPS_TO_ITS_WHOLE_PACE;
        self.pace_once_set_off() * share.min(1.)
    }

    fn pace_once_set_off(&self) -> f32 {
        (PACE + PACE_UP * self.steps as f32).min(PACE_MOST)
    }

    fn plant(&mut self) {
        while self.planted < self.gone + PLANTED_AHEAD_PAST_THE_WIDEST_PANE {
            let apart = APART_LEAST + self.draw(u64::from(APART_SPREAD)) as u32;
            self.planted += self.pace_once_set_off() * apart as f32;
            let cattails = match self.draw(2) {
                0 => Cattails::One,
                _ => Cattails::Two,
            };
            self.hurdles.push_back(Hurdle {
                from_where_the_round_began: self.planted,
                cattails,
            });
        }
    }

    pub fn pose(&self) -> &'static Drawing {
        const FLAP: [usize; 5] = [0, 1, 2, 1, 0];
        const STRIDE: f32 = 17.;
        match (self.stands(), self.share_of_a_jump_flown()) {
            (Stands::Ready, _) => &STANDS,
            (Stands::Running, Some(flown)) => &FLIES[FLAP[(flown * FLAP.len() as f32) as usize]],
            (Stands::Running, None) => &RUNS[(self.gone / STRIDE) as usize % RUNS.len()],
            (Stands::Falling(_), _) if self.is_dropping() => &STUMBLES,
            (Stands::Falling(_) | Stands::Over, _) => &LIES,
        }
    }

    pub fn wind(&self, ahead: f32) -> Wind {
        let planted = self.gone + ahead;
        let phase = self.steps as f32 * 0.083 - planted / 109.;
        Wind(0.085 * phase.sin())
    }

    fn meets(&self) -> bool {
        let duck = self.pose().shape();
        let height = self.height();
        self.hurdles_by_how_far_ahead_they_are()
            .any(|(ahead, cattails)| {
                duck.meets(cattails.drawing().shape(), ahead, height, self.wind(ahead))
            })
    }

    /// SplitMix64: one of `among`, and the seed the next draw takes.
    fn draw(&mut self, among: u64) -> u64 {
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut drawn = self.seed;
        drawn = (drawn ^ (drawn >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        drawn = (drawn ^ (drawn >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (drawn ^ (drawn >> 31)) % among
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(seed: u64) -> Round {
        let mut round = Round::new();
        round.lay_the_course(seed);
        round
    }

    fn started(seed: u64) -> Round {
        let mut round = laid(seed);
        round.press();
        round
    }

    fn standing(round: &Round) -> Vec<(f32, Cattails)> {
        round.hurdles_by_how_far_ahead_they_are().collect()
    }

    fn nearest_yet_to_pass(round: &Round) -> f32 {
        (round.hurdles_by_how_far_ahead_they_are())
            .map(|(ahead, _)| ahead)
            .find(|nearest| *nearest > 0.)
            .unwrap_or(f32::MAX)
    }

    fn played_by_someone_who_watches_the_nearest_hurdle(seed: u64, steps: u32) -> Round {
        let mut round = started(seed);
        for _ in 0..steps {
            let lead = round.pace() * (JUMP_STEPS / 2) as f32;
            if nearest_yet_to_pass(&round) < lead {
                round.press();
            }
            round.step();
        }
        round
    }

    #[test]
    fn nothing_moves_before_the_first_press() {
        let mut round = laid(7);
        let still = round.clone();
        round.step();
        assert_eq!(round, still);
        assert!(!round.moves());
    }

    #[test]
    fn no_hurdle_once_shown_moves_as_the_seed_comes_or_as_the_round_begins() {
        let before_its_seed = standing(&Round::new());
        assert_eq!(before_its_seed.len(), 1);
        for seed in 0..64 {
            let mut round = laid(seed);
            let course = standing(&round);
            assert!(course.len() > 1);
            assert!(course.starts_with(&before_its_seed));
            round.press();
            assert_eq!(standing(&round), course);
        }
    }

    #[test]
    fn a_seed_that_comes_once_the_round_began_changes_nothing() {
        let mut round = Round::new();
        round.press();
        round.step();
        let begun = round.clone();
        round.lay_the_course(7);
        assert_eq!(round, begun);
    }

    #[test]
    fn a_duck_nobody_jumps_falls_at_the_first_hurdle_and_then_nothing_moves() {
        let mut round = started(7);
        while round.moves() {
            round.step();
        }
        assert_eq!(round.stands(), Stands::Over);
        assert!(
            nearest_yet_to_pass(&round) < 56.,
            "{}",
            nearest_yet_to_pass(&round)
        );
        let still = round.clone();
        round.step();
        assert_eq!(round, still);
    }

    #[test]
    fn a_duck_caught_in_the_air_comes_down_and_never_rises_again() {
        let mut round = started(7);
        while nearest_yet_to_pass(&round) > 120. {
            round.step();
        }
        round.press();
        while round.stands() == Stands::Running {
            round.step();
        }
        let mut height = round.height();
        assert!(height > 0.);
        while round.moves() {
            round.step();
            assert!(round.height() <= height);
            height = round.height();
        }
        assert_eq!(round.height(), 0.);
    }

    #[test]
    fn a_press_as_it_falls_starts_nothing_and_the_next_one_starts_from_nought() {
        let mut round = started(7);
        while round.stands() == Stands::Running {
            round.step();
        }
        let count = round.count();
        assert!(count > 0);
        round.press();
        assert!(matches!(round.stands(), Stands::Falling(_)));
        while round.moves() {
            round.step();
        }
        assert_eq!(round.count(), count, "its count stays to be read");
        round.press();
        assert_eq!((round.stands(), round.count()), (Stands::Running, 0));
    }

    #[test]
    fn a_press_aloft_does_not_jump_again() {
        let mut round = started(7);
        round.press();
        (0..10).for_each(|_| round.step());
        let height = round.height();
        round.press();
        assert_eq!(round.height(), height);
    }

    #[test]
    fn every_hurdle_of_a_long_round_can_be_jumped_at_every_pace() {
        for seed in 0..64 {
            let round = played_by_someone_who_watches_the_nearest_hurdle(seed, 12_000);
            assert_eq!(
                round.stands(),
                Stands::Running,
                "seed {seed}: {}",
                round.count()
            );
        }
    }

    #[test]
    fn cattails_stand_as_far_as_the_widest_pane_shows_and_none_gathers_behind() {
        let round = played_by_someone_who_watches_the_nearest_hurdle(3, 12_000);
        let last = round
            .hurdles_by_how_far_ahead_they_are()
            .last()
            .map(|(ahead, _)| ahead);
        assert!(
            last.is_some_and(|ahead| ahead > PLANTED_AHEAD_PAST_THE_WIDEST_PANE / 2.),
            "{last:?}"
        );
        assert!(round.hurdles_by_how_far_ahead_they_are().count() < 16);
    }

    #[test]
    fn the_next_round_is_another_course() {
        let mut round = started(7);
        let first: Vec<_> = round.hurdles.iter().cloned().collect();
        while round.moves() {
            round.step();
        }
        round.press();
        let second: Vec<_> = round.hurdles.iter().cloned().collect();
        assert_ne!(first, second);
    }
}
