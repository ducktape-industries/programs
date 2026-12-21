//! A private race against a courier, a hunter and an interceptor.
//! Each chooses an intent from the same pre-step court.

use crate::game::{BEAT, Control, DASH, Round, SALVOS, STEP, TILE};
use crate::relays::Power;

pub const PLAYER: u64 = 0;
pub const RIVALS: [u64; 3] = [1, 2, 3];
const SWING: u64 = 2 * SALVOS as u64 * BEAT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Practice {
    pub round: Round,
    pub started: bool,
}

impl Default for Practice {
    fn default() -> Self {
        let mut round = Round::default();
        round.game.join(PLAYER);
        for rival in RIVALS {
            round.game.join(rival);
        }
        Self {
            round,
            started: false,
        }
    }
}

impl Practice {
    pub fn steer(&mut self, control: Control) {
        if self.round.rush.champion.is_none() {
            self.started = true;
            self.round.practice_input(PLAYER, control);
        }
    }

    pub fn advance(&mut self, tick: u64) {
        if !self.started {
            return;
        }
        while self.round.game.step < tick / STEP && self.round.rush.champion.is_none() {
            let controls = RIVALS.map(|id| (id, self.pilot(id)));
            for (id, control) in controls {
                self.round.practice_input(id, control);
                if self.round.rush.champion.is_some() {
                    return;
                }
            }
            self.round.practice_step();
        }
    }

    pub fn rematch(&mut self) {
        let step = self.round.game.step;
        let mut relays = self.round.relays;
        relays.rotate();
        *self = Self::default();
        self.round.relays = relays;
        self.round.rush.relocate(step);
    }

    fn pilot(&self, id: u64) -> Control {
        let game = &self.round.game;
        let rush = &self.round.rush;
        let ship = &game.pilots[&id];
        let pos = ship.pos;
        let nearest = game
            .pilots
            .iter()
            .filter(|(other, _)| **other != id)
            .map(|(_, foe)| foe.pos)
            .min_by_key(|foe| pos.distance(*foe))
            .unwrap_or(rush.core);
        let close = pos.distance(nearest) < i64::from(DASH).pow(2);
        let exposed = rush.armor == 0;
        let courier = id == RIVALS[0];
        let hunter = id == RIVALS[1];
        let race = courier || exposed || !hunter && !close;
        let target = if race { rush.core } else { nearest };
        let gap = pos.distance(target);
        let wants = match id {
            runner if runner == RIVALS[0] => Power::Warp,
            sniper if sniper == RIVALS[1] => Power::Rail,
            _ => Power::Twin,
        };
        let relay = self
            .round
            .relays
            .stations()
            .find_map(|(site, power, owner)| {
                let detour = !courier || pos.distance(site) + site.distance(target) < gap;
                let take = !exposed && !close && detour && wants == power && owner != Some(id);
                take.then_some(site)
            });
        let destination = relay.unwrap_or(target);
        let dx = destination.x - pos.x;
        let dy = destination.y - pos.y;
        let side = if (game.step / SWING + id).is_multiple_of(2) {
            1
        } else {
            -1
        };
        let strafe = relay.is_none() && !race && gap < i64::from(DASH + TILE).pow(2);
        let axis = |along: i32, across: i32| {
            if strafe {
                (side * across).signum() as i8
            } else if along.abs() > crate::game::HULL {
                along.signum() as i8
            } else {
                0
            }
        };
        let ready = gap <= i64::from(DASH * 2).pow(2);
        let pressed = if ship.control.pressed {
            ship.remaining > 0
        } else {
            ready
        };
        let cover = exposed && close && !courier && ship.remaining > 1;
        let aim = if cover { nearest } else { target };
        let dashing = ship.remaining == 1;
        Control {
            horizontal: axis(dx, -dy),
            vertical: axis(dy, dx),
            target: if dashing { destination } else { aim },
            pressed,
        }
    }
}
