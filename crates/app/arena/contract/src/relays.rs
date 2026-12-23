//! Pilots can hold multiple relays. The sockets stay put when a pickup
//! rotates their powers. Only uncontested occupation transfers a socket.
use crate::game::{Game, HEIGHT, HULL, Point, TILE, WIDTH};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PAD: i32 = HEIGHT / 20;
pub const WALL_X: i32 = HULL / 2;
pub const WALL_Y: i32 = HEIGHT / 16;
pub const WALLS: [Point; 4] = [
    Point {
        x: WIDTH / 3,
        y: HEIGHT / 4,
    },
    Point {
        x: WIDTH / 3,
        y: HEIGHT * 3 / 4,
    },
    Point {
        x: WIDTH * 2 / 3,
        y: HEIGHT / 4,
    },
    Point {
        x: WIDTH * 2 / 3,
        y: HEIGHT * 3 / 4,
    },
];
const SITES: [Point; 3] = [
    Point {
        x: WIDTH / 4,
        y: HEIGHT / 2,
    },
    Point {
        x: WIDTH * 3 / 4,
        y: HEIGHT / 2,
    },
    Point {
        x: WIDTH / 2,
        y: HEIGHT * 3 / 4,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub enum Power {
    Rail,
    Twin,
    Warp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshSerialize, BorshDeserialize)]
pub struct Relays {
    pub rail: Option<u64>,
    pub twin: Option<u64>,
    pub warp: Option<u64>,
    order: [Power; 3],
}

impl Default for Relays {
    fn default() -> Self {
        Self {
            rail: None,
            twin: None,
            warp: None,
            order: [Power::Rail, Power::Twin, Power::Warp],
        }
    }
}

impl Relays {
    pub fn stations(&self) -> impl Iterator<Item = (Point, Power, Option<u64>)> {
        SITES.into_iter().zip(self.order).map(|(pos, power)| {
            let owner = match power {
                Power::Rail => self.rail,
                Power::Twin => self.twin,
                Power::Warp => self.warp,
            };
            (pos, power, owner)
        })
    }

    pub(crate) fn settle(&mut self, game: &Game) {
        for (pos, power) in SITES.into_iter().zip(self.order) {
            let mut inside = game
                .pilots
                .iter()
                .filter(|(_, ship)| pos.distance(ship.pos) <= i64::from(PAD).pow(2));
            let Some((&id, _)) = inside.next() else {
                continue;
            };
            if inside.next().is_some() {
                continue;
            }
            match power {
                Power::Rail => self.rail = Some(id),
                Power::Twin => self.twin = Some(id),
                Power::Warp => self.warp = Some(id),
            }
        }
    }

    pub(crate) fn drop_pilot(&mut self, id: u64) {
        for owner in [&mut self.rail, &mut self.twin, &mut self.warp] {
            if *owner == Some(id) {
                *owner = None;
            }
        }
    }

    pub(crate) fn rotate(&mut self) {
        self.order.rotate_left(1);
        self.rail = None;
        self.twin = None;
        self.warp = None;
    }

    pub(crate) fn blocks(&self, owner: u64, pos: Point) -> bool {
        self.rail != Some(owner)
            && WALLS
                .iter()
                .any(|wall| (pos.x - wall.x).abs() <= WALL_X && (pos.y - wall.y).abs() <= WALL_Y)
    }

    pub(crate) fn clear_landing(&self, game: &mut Game, id: u64, to: Point) {
        if self.warp == Some(id) {
            game.shots
                .retain(|bolt| bolt.owner == id || bolt.pos.distance(to) > i64::from(TILE).pow(2));
        }
    }
}
