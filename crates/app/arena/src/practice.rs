//! Practice: one player against computer rivals on the public court's rules,
//! run whole by whoever plays it. A rival's control is a function of the game.

use crate::game::{BEAT, Control, Game, SALVOS, STEP, UNIT};

pub const PLAYER: u64 = 0;
pub const RIVALS: [u64; 3] = [1, 2, 3];
const TILE: i64 = 80 * UNIT as i64;
const NEAR: i64 = 2 * TILE;
const FAR: i64 = 4 * TILE;
const REACH: i64 = 5 * TILE;
const SWING: u64 = 2 * SALVOS as u64 * BEAT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Practice {
    pub game: Game,
}

impl Default for Practice {
    fn default() -> Self {
        let mut game = Game::default();
        game.join(PLAYER);
        for rival in RIVALS {
            game.join(rival);
        }
        Self { game }
    }
}

impl Practice {
    pub fn steer(&mut self, control: Control) {
        self.game.steer(PLAYER, control);
    }

    pub fn advance(&mut self, tick: u64) {
        while self.game.step < tick / STEP {
            for rival in RIVALS {
                let Some(control) = pilot(&self.game, rival) else {
                    continue;
                };
                let unchanged = self
                    .game
                    .pilots
                    .get(&rival)
                    .is_some_and(|ship| ship.control == control);
                if !unchanged {
                    self.game.steer(rival, control);
                }
            }
            self.game.advance((self.game.step + 1) * STEP);
        }
    }
}

fn pilot(game: &Game, id: u64) -> Option<Control> {
    let ship = game.pilots.get(&id)?;
    let (_, foe) = game
        .pilots
        .iter()
        .filter(|(other, _)| **other != id)
        .min_by_key(|(_, foe)| ship.pos.distance(foe.pos))?;
    let dx = i64::from(foe.pos.x - ship.pos.x);
    let dy = i64::from(foe.pos.y - ship.pos.y);
    let gap = ship.pos.distance(foe.pos);
    let radial = if gap > FAR * FAR {
        1
    } else if gap < NEAR * NEAR {
        -1
    } else {
        0
    };
    let side = if (game.step / SWING + id).is_multiple_of(2) {
        1
    } else {
        -1
    };
    let axis = |along: i64, across: i64| (along * radial + across * side).signum() as i8;
    let in_reach = gap <= REACH * REACH;
    let pressed = if ship.control.pressed {
        ship.remaining > 0
    } else {
        in_reach
    };
    Some(Control {
        horizontal: axis(dx, -dy),
        vertical: axis(dy, dx),
        target: foe.pos,
        pressed,
    })
}
