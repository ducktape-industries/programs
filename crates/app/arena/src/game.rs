//! One fixed-point simulation for replay and presentation. Events change the
//! controls at a boundary; an uninterrupted burst has the same trajectory
//! however the leader partitions the intervening ticks.

use borsh::{BorshDeserialize, BorshSerialize};
use std::collections::BTreeMap;

pub const UNIT: i32 = 256;
pub const WIDTH: i32 = 960 * UNIT;
pub const HEIGHT: i32 = 640 * UNIT;
pub const HULL: i32 = 14 * UNIT;
pub const HEALTH: u8 = 5;
pub const SALVOS: u8 = 5;
pub const STEP: u64 = 10;
pub const BEAT: u64 = 12;
const SPEED: i32 = 3 * UNIT;
const SHOT: i32 = SPEED * 3;
const LANES: [i32; 5] = [-2, -1, 0, 1, 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const CENTER: Self = Self {
        x: WIDTH / 2,
        y: HEIGHT / 2,
    };

    pub(crate) fn distance(self, other: Self) -> i64 {
        i64::from(self.x - other.x).pow(2) + i64::from(self.y - other.y).pow(2)
    }

    fn toward(x: i32, y: i32, speed: i32) -> Self {
        let length = (i64::from(x).pow(2) + i64::from(y).pow(2)).isqrt();
        if length == 0 {
            return Self::default();
        }
        let scale = |n| (i64::from(n) * i64::from(speed) / length) as i32;
        Self {
            x: scale(x),
            y: scale(y),
        }
    }

    fn slide(self, velocity: Self, steps: u64) -> Self {
        let axis = |at: i32, v: i32, wall: i32| {
            let n = i64::try_from(steps).unwrap_or(i64::MAX);
            i64::from(v)
                .saturating_mul(n)
                .saturating_add(i64::from(at))
                .clamp(i64::from(HULL), i64::from(wall - HULL)) as i32
        };
        Self {
            x: axis(self.x, velocity.x, WIDTH),
            y: axis(self.y, velocity.y, HEIGHT),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Control {
    pub horizontal: i8,
    pub vertical: i8,
    pub target: Point,
    pub pressed: bool,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            horizontal: 0,
            vertical: 0,
            target: Point::CENTER,
            pressed: false,
        }
    }
}

impl Control {
    pub fn read(body: &[u8]) -> Option<Self> {
        let (1, input) = abi::decode::<(u8, Self)>(body).ok()? else {
            return None;
        };
        let valid = (-1..=1).contains(&input.horizontal)
            && (-1..=1).contains(&input.vertical)
            && (0..=WIDTH).contains(&input.target.x)
            && (0..=HEIGHT).contains(&input.target.y);
        valid.then_some(input)
    }

    pub fn body(self) -> Vec<u8> {
        abi::encode(&(1u8, self))
    }

    fn velocity(self) -> Point {
        Point::toward(
            i32::from(self.horizontal) * UNIT,
            i32::from(self.vertical) * UNIT,
            SPEED,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Ship {
    pub pos: Point,
    pub control: Control,
    pub health: u8,
    pub score: u64,
    pub remaining: u8,
    pub fired: Option<u64>,
    pub impact: Option<(u64, Point)>,
    pub knockout: Option<(u64, Point)>,
}

impl Ship {
    fn new(pos: Point) -> Self {
        Self {
            pos,
            control: Control::default(),
            health: HEALTH,
            score: 0,
            remaining: 0,
            fired: None,
            impact: None,
            knockout: None,
        }
    }

    fn fire(&mut self, id: u64, step: u64, shots: &mut Vec<Bolt>) {
        let ready = self.fired.is_none_or(|last| step >= last + BEAT);
        let firing = self.remaining > 0 && ready;
        if !firing {
            return;
        }
        self.fired = Some(step);
        self.remaining -= 1;
        let Point { mut x, y } = Point {
            x: self.control.target.x - self.pos.x,
            y: self.control.target.y - self.pos.y,
        };
        if (x, y) == (0, 0) {
            x = UNIT;
        }
        for lane in LANES {
            let v = Point::toward(x * 8 - y * lane, y * 8 + x * lane, SHOT);
            shots.push(Bolt {
                owner: id,
                pos: self.pos,
                velocity: v,
            });
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Bolt {
    pub owner: u64,
    pub pos: Point,
    pub velocity: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Game {
    pub step: u64,
    pub pilots: BTreeMap<u64, Ship>,
    pub shots: Vec<Bolt>,
}

impl Game {
    fn spawn(&self) -> Point {
        let pads = [
            (1, 1),
            (7, 7),
            (1, 7),
            (7, 1),
            (4, 1),
            (4, 7),
            (1, 4),
            (7, 4),
            (4, 4),
        ];
        pads.into_iter()
            .map(|(x, y)| Point {
                x: WIDTH / 8 * x,
                y: HEIGHT / 8 * y,
            })
            .max_by_key(|pad| {
                self.pilots
                    .values()
                    .map(|ship| pad.distance(ship.pos))
                    .min()
            })
            .unwrap_or(Point::CENTER)
    }

    pub fn join(&mut self, id: u64) {
        let pad = self.spawn();
        self.pilots.entry(id).or_insert_with(|| Ship::new(pad));
    }

    pub fn leave(&mut self, id: u64) {
        self.pilots.remove(&id);
        self.shots.retain(|shot| shot.owner != id);
    }

    pub fn steer(&mut self, id: u64, control: Control) {
        let Some(ship) = self.pilots.get_mut(&id) else {
            return;
        };
        if control.pressed != ship.control.pressed {
            ship.remaining = if control.pressed { SALVOS } else { 0 };
        }
        ship.control = control;
        ship.fire(id, self.step, &mut self.shots);
    }

    pub fn moving(&self) -> bool {
        !self.shots.is_empty()
            || self.pilots.values().any(|ship| {
                ship.remaining != 0 || ship.pos.slide(ship.control.velocity(), 1) != ship.pos
            })
    }

    pub fn advance(&mut self, tick: u64) {
        self.advance_to(tick, true);
    }

    pub fn project(&mut self, tick: u64) {
        self.advance_to(tick, false);
    }

    fn advance_to(&mut self, tick: u64, resolve: bool) {
        let goal = tick / STEP;
        while self.step < goal {
            let firing = self.pilots.values().any(|ship| ship.remaining > 0);
            let quiet = !firing && self.shots.is_empty();
            let steps = if quiet { goal - self.step } else { 1 };
            self.step += steps;
            for (&id, ship) in &mut self.pilots {
                ship.pos = ship.pos.slide(ship.control.velocity(), steps);
                ship.fire(id, self.step, &mut self.shots);
            }
            self.collisions(resolve);
        }
    }

    fn collisions(&mut self, resolve: bool) {
        let mut kills = Vec::new();
        self.shots.retain_mut(|shot| {
            shot.pos.x += shot.velocity.x;
            shot.pos.y += shot.velocity.y;
            let inside = (0..=WIDTH).contains(&shot.pos.x) && (0..=HEIGHT).contains(&shot.pos.y);
            if !inside {
                return false;
            }
            let victim = self.pilots.iter_mut().find(|(id, ship)| {
                **id != shot.owner && shot.pos.distance(ship.pos) <= i64::from(HULL).pow(2)
            });
            let Some((&id, ship)) = victim else {
                return true;
            };
            if !resolve {
                return false;
            }
            if ship.health > 0 {
                ship.health -= 1;
                ship.impact = Some((self.step, shot.pos));
                if ship.health == 0 {
                    kills.push((id, shot.owner));
                }
            }
            false
        });
        for (victim, scorer) in kills {
            if let Some(ship) = self.pilots.get_mut(&scorer) {
                ship.score += 1;
            }
            let pad = self.spawn();
            if let Some(ship) = self.pilots.get_mut(&victim) {
                ship.knockout = Some((self.step, ship.pos));
                ship.pos = pad;
                ship.health = HEALTH;
                ship.remaining = 0;
            }
        }
    }
}
