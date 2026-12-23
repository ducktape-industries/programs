//! One round: a duck runs on a field that comes at it ever faster, and a press jumps the reeds. The
//! same seed and the same presses play the same round.
use std::collections::VecDeque;
use std::f32::consts::PI;

/// How long a step is, in milliseconds: the clock's period while a round moves.
pub const STEP_MS: i64 = 16;

/// Where the duck's left edge stands, and how wide it is.
pub const DUCK_AT: f32 = 54.;
pub const DUCK: f32 = 58.;

/// How far ahead reeds are planted: past the widest pane a room is given.
const SIGHT: f32 = 2400.;

const REED: f32 = 12.;
const REED_APART: f32 = 15.;

/// The field's pace in px a step: at the start, what each step adds, and at most.
const PACE: f32 = 3.84;
const PACE_UP: f32 = 0.0006;
const PACE_MOST: f32 = 6.7;

/// A jump: how high, and how many steps from the ground to the ground.
const JUMP: f32 = 74.;
const JUMP_STEPS: u32 = 41;

/// The steps between one hurdle and the next: at least a jump and time to see the next one.
const APART_LEAST: u32 = JUMP_STEPS + 24;
const APART_SPREAD: u32 = 40;

/// How much of the duck's box is air: at its back, at its beak, and under its feet.
const BACK: f32 = 14.;
const BEAK: f32 = 14.;
const FEET: f32 = 6.;

/// How long the duck takes to lie down. A press meant for the jump it missed lands in here.
const FALL_STEPS: u32 = 26;

/// How many milliseconds of running count one.
const COUNT_MS: u32 = 45;

#[derive(Clone, Debug, PartialEq)]
pub struct Hurdle {
    /// How far its left edge is from where the round began.
    at: f32,
    pub reeds: u8,
    pub tall: f32,
}

impl Hurdle {
    fn wide(&self) -> f32 {
        REED + REED_APART * f32::from(self.reeds - 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Before the first press.
    Ready,
    Running,
    /// It met a reed, this many steps ago.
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
    hurdles: VecDeque<Hurdle>,
    planted: f32,
    seed: u64,
}

impl Round {
    pub fn new(seed: u64) -> Self {
        Self {
            stands: Stands::Ready,
            steps: 0,
            gone: 0.,
            aloft: None,
            hurdles: VecDeque::new(),
            planted: 0.,
            seed,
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

    pub fn aloft(&self) -> bool {
        self.aloft.is_some()
    }

    /// How high the duck's feet are.
    pub fn height(&self) -> f32 {
        self.aloft.map_or(0., |steps| {
            JUMP * (PI * steps as f32 / JUMP_STEPS as f32).sin()
        })
    }

    /// The hurdles still ahead or in sight behind, each with the left edge it stands at now.
    pub fn hurdles(&self) -> impl Iterator<Item = (f32, &Hurdle)> {
        (self.hurdles.iter()).map(|hurdle| (hurdle.at - self.gone, hurdle))
    }

    /// The one thing a person does: it starts a round, jumps in one, and starts the next.
    pub fn press(&mut self) {
        match self.stands {
            Stands::Ready => self.start(),
            Stands::Over => {
                *self = Self::new(self.seed);
                self.start();
            }
            Stands::Running if self.aloft.is_none() => self.aloft = Some(0),
            Stands::Running | Stands::Falling(_) => {}
        }
    }

    fn start(&mut self) {
        self.stands = Stands::Running;
        self.planted = SIGHT / 4.;
        self.plant();
    }

    pub fn step(&mut self) {
        match self.stands {
            Stands::Running => self.run(),
            Stands::Falling(steps) if steps >= FALL_STEPS => self.stands = Stands::Over,
            Stands::Falling(steps) => {
                self.stands = Stands::Falling(steps + 1);
                self.aloft = self.landing();
            }
            Stands::Ready | Stands::Over => {}
        }
    }

    fn run(&mut self) {
        self.steps += 1;
        self.gone += self.pace();
        self.aloft = self.landing();
        while (self.hurdles.front()).is_some_and(|first| first.at + first.wide() < self.gone) {
            self.hurdles.pop_front();
        }
        self.plant();
        if self.meets() {
            self.stands = Stands::Falling(0);
        }
    }

    fn landing(&self) -> Option<u32> {
        self.aloft
            .map(|steps| steps + 1)
            .filter(|steps| *steps < JUMP_STEPS)
    }

    fn pace(&self) -> f32 {
        (PACE + PACE_UP * self.steps as f32).min(PACE_MOST)
    }

    fn plant(&mut self) {
        while self.planted < self.gone + SIGHT {
            let reeds = 1 + self.draw(2) as u8;
            let tall = 26. + 4. * self.draw(3) as f32;
            self.hurdles.push_back(Hurdle {
                at: self.planted,
                reeds,
                tall,
            });
            let apart = APART_LEAST + self.draw(u64::from(APART_SPREAD)) as u32;
            self.planted += self.pace() * apart as f32;
        }
    }

    fn meets(&self) -> bool {
        let (back, beak) = (DUCK_AT + BACK, DUCK_AT + DUCK - BEAK);
        let feet = self.height() + FEET;
        self.hurdles()
            .any(|(left, hurdle)| left < beak && left + hurdle.wide() > back && feet < hurdle.tall)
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

    fn started(seed: u64) -> Round {
        let mut round = Round::new(seed);
        round.press();
        round
    }

    /// The left edge of the nearest hurdle the duck has yet to pass.
    fn ahead(round: &Round) -> f32 {
        let past = DUCK_AT + BACK;
        (round.hurdles())
            .find(|(left, hurdle)| left + hurdle.wide() > past)
            .map_or(f32::MAX, |(left, _)| left)
    }

    /// Presses where someone who watches the nearest reed would.
    fn played(seed: u64, steps: u32) -> Round {
        let mut round = started(seed);
        for _ in 0..steps {
            let lead = round.pace() * 9.;
            if ahead(&round) < DUCK_AT + DUCK - BEAK + lead {
                round.press();
            }
            round.step();
        }
        round
    }

    #[test]
    fn nothing_moves_before_the_first_press() {
        let mut round = Round::new(7);
        let still = round.clone();
        round.step();
        assert_eq!(round, still);
        assert!(!round.moves());
    }

    #[test]
    fn a_duck_nobody_jumps_falls_at_the_first_reed_and_then_nothing_moves() {
        let mut round = started(7);
        while round.moves() {
            round.step();
        }
        assert_eq!(round.stands(), Stands::Over);
        let left = ahead(&round);
        assert!(left < DUCK_AT + DUCK - BEAK, "{left}");
        let still = round.clone();
        round.step();
        assert_eq!(round, still);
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
            let round = played(seed, 12_000);
            assert_eq!(
                round.stands(),
                Stands::Running,
                "seed {seed}: {}",
                round.count()
            );
        }
    }

    #[test]
    fn reeds_stand_as_far_as_the_widest_pane_shows_and_none_gathers_behind() {
        let round = played(3, 12_000);
        let last = round.hurdles().last().map(|(left, _)| left);
        assert!(last.is_some_and(|left| left > SIGHT / 2.), "{last:?}");
        assert!(round.hurdles().count() < 16);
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
