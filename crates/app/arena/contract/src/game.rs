//! One fixed-point simulation for replay and presentation. Events change the
//! controls at a boundary; an uninterrupted burst has the same trajectory
//! however the leader partitions the intervening ticks.
use crate::relays::Relays;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeMap;

pub const UNIT: i32 = 256;
pub const WIDTH: i32 = 960 * UNIT;
pub const HEIGHT: i32 = 640 * UNIT;
pub const HULL: i32 = 10 * UNIT;
pub const SHIELD: u8 = 3;
pub const HEALTH: u8 = 5;
pub const SALVOS: u8 = 5;
pub const STEP: u64 = 10;
pub const BEAT: u64 = 20;
pub const COLUMNS: i32 = 18;
pub const ROWS: i32 = 12;
pub const TILE: i32 = WIDTH / COLUMNS;
pub const DASH: i32 = TILE * 2;
pub const RADIUS: i32 = TILE / 2;
pub const VALUE: u64 = 2;
pub const GOAL: u64 = VALUE * HEALTH as u64;
const SPEED: i32 = 3 * UNIT / 2;
const SHOT: i32 = SPEED * 3;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize,
)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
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

    fn landing(&self, warp: bool) -> Option<Point> {
        let fired = self.fired?;
        let spent = self.control.pressed && self.remaining == 0;
        let alive = self.knockout.is_none_or(|(step, _)| fired > step);
        let charged = spent && alive;
        if !charged {
            return None;
        }
        let target = self.control.target;
        let reach = if warp { DASH * 2 } else { DASH };
        let distance = self.pos.distance(target).isqrt().min(i64::from(reach));
        let path = Point::toward(
            target.x - self.pos.x,
            target.y - self.pos.y,
            distance as i32,
        );
        Some(self.pos.slide(path, 1))
    }

    fn fire(&mut self, id: u64, step: u64, relays: &Relays, shots: &mut Vec<Bolt>) {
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
        let speed = if relays.rail == Some(id) {
            SHOT * 2
        } else {
            SHOT
        };
        let velocity = Point::toward(x * UNIT, y * UNIT, speed);
        let mut launch = |pos| {
            shots.push(Bolt {
                owner: id,
                pos,
                velocity,
            })
        };
        if relays.twin == Some(id) {
            let offset = Point::toward(-y * UNIT, x * UNIT, HULL * 3 / 4);
            for side in [-1, 1] {
                launch(Point {
                    x: self.pos.x + side * offset.x,
                    y: self.pos.y + side * offset.y,
                });
            }
        } else {
            launch(self.pos);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub struct Bolt {
    pub owner: u64,
    pub pos: Point,
    pub velocity: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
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

    fn leave(&mut self, id: u64) {
        self.pilots.remove(&id);
        self.shots.retain(|shot| shot.owner != id);
    }

    pub fn moving(&self) -> bool {
        !self.shots.is_empty()
            || self.pilots.values().any(|ship| {
                ship.remaining != 0 || ship.pos.slide(ship.control.velocity(), 1) != ship.pos
            })
    }

    fn collisions(&mut self, rush: &mut Rush, relays: &mut Relays, resolve: bool) -> Option<u64> {
        let mut kills = Vec::new();
        self.shots.retain_mut(|shot| {
            shot.pos.x += shot.velocity.x;
            shot.pos.y += shot.velocity.y;
            let inside = (0..=WIDTH).contains(&shot.pos.x) && (0..=HEIGHT).contains(&shot.pos.y);
            let stopped = !inside || relays.blocks(shot.owner, shot.pos);
            if stopped {
                return false;
            }
            let victim = self.pilots.iter_mut().find(|(id, ship)| {
                **id != shot.owner && shot.pos.distance(ship.pos) <= i64::from(HULL).pow(2)
            });
            let Some((&id, ship)) = victim else {
                let strike = rush.armor > 0 && rush.in_reach(shot.pos);
                let damage = strike && resolve;
                if damage {
                    rush.armor -= 1;
                }
                return !strike;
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
        if kills.is_empty() {
            return None;
        }
        let mut winner = None;
        for (victim, scorer) in kills {
            relays.drop_pilot(victim);
            if let Some(ship) = self.pilots.get_mut(&scorer) {
                ship.score += 1;
                if rush.points(scorer, ship) >= GOAL {
                    winner.get_or_insert(scorer);
                }
            }
            let pad = self.spawn();
            if let Some(ship) = self.pilots.get_mut(&victim) {
                ship.knockout = Some((self.step, ship.pos));
                ship.pos = pad;
                ship.health = HEALTH;
                ship.remaining = 0;
            }
        }
        relays.settle(self);
        winner
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub struct Rush {
    pub core: Point,
    pub armor: u8,
    pub captures: BTreeMap<u64, u64>,
    pub prize: Option<(u64, Point, u64)>,
    pub trail: Option<(u64, Point, Point, u64)>,
    pub champion: Option<Victory>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub enum Victory {
    Knockout(u64),
    Core(u64),
}

impl Victory {
    pub fn winner(self) -> u64 {
        match self {
            Self::Knockout(id) | Self::Core(id) => id,
        }
    }
}

impl Default for Rush {
    fn default() -> Self {
        Self {
            core: Point {
                x: WIDTH / 2,
                y: HEIGHT / 2 - DASH,
            },
            armor: SHIELD,
            captures: BTreeMap::new(),
            prize: None,
            trail: None,
            champion: None,
        }
    }
}

impl Rush {
    pub fn points(&self, id: u64, ship: &Ship) -> u64 {
        ship.score + self.captures.get(&id).copied().unwrap_or_default() * VALUE
    }

    fn in_reach(&self, pos: Point) -> bool {
        self.core.distance(pos) <= i64::from(RADIUS).pow(2)
    }

    pub(crate) fn relocate(&mut self, step: u64) {
        let right = self.core.x < WIDTH / 2 || self.core.x == WIDTH / 2 && step.is_multiple_of(2);
        self.core.x = if right { WIDTH * 5 / 6 } else { WIDTH / 6 };
        self.core.y = (1 + (step % 3) as i32) * (HEIGHT / 4);
        self.armor = SHIELD;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Round {
    pub game: Game,
    pub rush: Rush,
    pub relays: Relays,
}

#[derive(Clone, Copy, PartialEq)]
enum Play {
    Public,
    Solo,
    Project,
}

impl Round {
    pub fn leave(&mut self, id: u64) {
        self.game.leave(id);
        self.rush.captures.remove(&id);
        self.relays.drop_pilot(id);
        self.relays.settle(&self.game);
        if self.game.pilots.is_empty() {
            self.rush = Rush::default();
            self.relays = Relays::default();
        }
    }

    pub fn landing(&self, id: u64) -> Option<Point> {
        self.game
            .pilots
            .get(&id)?
            .landing(self.relays.warp == Some(id))
    }

    pub fn steer(&mut self, id: u64, control: Control) {
        self.input(id, control, Play::Public);
    }

    pub fn predict(&mut self, id: u64, control: Control) {
        self.input(id, control, Play::Project);
    }

    pub(crate) fn practice_input(&mut self, id: u64, control: Control) {
        self.input(id, control, Play::Solo);
    }

    fn input(&mut self, id: u64, control: Control, play: Play) {
        let landing = if control.pressed {
            None
        } else {
            self.landing(id)
        };
        let Some(ship) = self.game.pilots.get_mut(&id) else {
            return;
        };
        let changed = control.pressed != ship.control.pressed;
        if changed {
            ship.remaining = if control.pressed { SALVOS } else { 0 };
        }
        ship.control = control;
        ship.fire(id, self.game.step, &self.relays, &mut self.game.shots);
        if let Some(to) = landing {
            self.rush.trail = Some((self.game.step, ship.pos, to, id));
            ship.pos = to;
            self.relays.clear_landing(&mut self.game, id, to);
            if play != Play::Project {
                self.relays.settle(&self.game);
            }
            self.resolve(play, None);
        }
    }

    pub fn advance(&mut self, tick: u64) {
        self.advance_to(tick / STEP, Play::Public);
    }

    pub fn project(&mut self, tick: u64) {
        self.advance_to(tick / STEP, Play::Project);
    }

    pub(crate) fn practice_step(&mut self) {
        self.advance_to(self.game.step + 1, Play::Solo);
    }

    fn advance_to(&mut self, goal: u64, play: Play) {
        while self.game.step < goal {
            let game = &mut self.game;
            let pickup = play != Play::Project
                && self.rush.armor == 0
                && game
                    .pilots
                    .values()
                    .any(|ship| self.rush.in_reach(ship.pos));
            let skip = !game.moving() && !pickup;
            let steps = if skip { goal - game.step } else { 1 };
            game.step += steps;
            for ship in game.pilots.values_mut() {
                ship.pos = ship.pos.slide(ship.control.velocity(), steps);
            }
            if play != Play::Project {
                self.relays.settle(game);
            }
            for (&id, ship) in &mut game.pilots {
                ship.fire(id, game.step, &self.relays, &mut game.shots);
            }
            let victor = game.collisions(&mut self.rush, &mut self.relays, play != Play::Project);
            self.resolve(play, victor);
        }
    }

    fn resolve(&mut self, play: Play, knockout: Option<u64>) {
        if play == Play::Project {
            return;
        }
        let win = knockout
            .map(Victory::Knockout)
            .or_else(|| self.collect().map(Victory::Core));
        if let Some(result) = win {
            if play == Play::Public {
                if matches!(result, Victory::Knockout(_)) {
                    self.relays.rotate();
                    self.relays.settle(&self.game);
                }
                self.rematch();
            }
            self.rush.champion = Some(result);
        }
    }

    fn collect(&mut self) -> Option<u64> {
        if self.rush.armor != 0 {
            return None;
        }
        let (&id, ship) = self
            .game
            .pilots
            .iter_mut()
            .filter(|(_, pilot)| self.rush.in_reach(pilot.pos))
            .min_by_key(|(_, pilot)| self.rush.core.distance(pilot.pos))?;
        ship.health = HEALTH;
        *self.rush.captures.entry(id).or_default() += 1;
        let won = self.rush.points(id, ship) >= GOAL;
        self.rush.prize = Some((self.game.step, self.rush.core, id));
        self.rush.relocate(self.game.step);
        self.relays.rotate();
        self.relays.settle(&self.game);
        won.then_some(id)
    }

    fn rematch(&mut self) {
        self.game.shots.clear();
        for ship in self.game.pilots.values_mut() {
            let control = ship.control;
            *ship = Ship::new(ship.pos);
            ship.control = control;
        }
        self.rush = Rush::default();
        self.rush.relocate(self.game.step);
    }
}
