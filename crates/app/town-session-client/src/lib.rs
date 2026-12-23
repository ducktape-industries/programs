//! Town's side of the host-verified session.watch wire: the leader's rows, applied as they come.
//! The host has checked who signed each update and the members check the rules, so this reads the
//! rows it knows and passes over the rest.
pub mod clock;
pub mod controller;
pub mod keys;
pub mod prediction;
pub mod receipts;

use std::collections::BTreeMap;
use town_contract::{Player, Pose, model, wire};
use view_wire::methods::SessionItem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Clock(clock::Error),
    Player(model::Error),
}

impl From<clock::Error> for Error {
    fn from(error: clock::Error) -> Self {
        Self::Clock(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    Reset,
    Reopening,
    Tick,
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    players: BTreeMap<Vec<u8>, Player>,
    tick: Option<u64>,
    clock: clock::SessionClock,
}

impl Default for Mirror {
    fn default() -> Self {
        Self::new()
    }
}

impl Mirror {
    pub fn new() -> Self {
        Self {
            players: BTreeMap::new(),
            tick: None,
            clock: clock::SessionClock::new(model::TICK_MICROS).expect("Town tick is nonzero"),
        }
    }

    pub fn tick(&self) -> Option<u64> {
        self.tick
    }

    pub fn player(&self, account: u64) -> Option<&Player> {
        self.players.get(&wire::player_key(account))
    }

    pub fn players(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
    }

    pub fn sample(&mut self, at_micros: u64) -> Result<Vec<(u64, Pose)>, Error> {
        let tick = self.clock.at(at_micros)?;
        let present = self.players.values().filter(|player| player.present);
        present
            .map(|player| {
                let pose = model::sample(player, tick).map_err(Error::Player)?;
                Ok((player.account, pose))
            })
            .collect()
    }

    pub fn presentation_tick(&mut self, at_micros: u64) -> Result<u64, Error> {
        Ok(self.clock.at(at_micros)?)
    }

    pub fn disconnect(&mut self) {
        self.clock.clear();
        self.tick = None;
    }

    fn write(&mut self, key: &[u8], value: Option<&[u8]>) {
        if !key.starts_with(wire::PLAYER_PREFIX) {
            return;
        }
        match value.and_then(|bytes| wire::decode_player(key, bytes).ok()) {
            Some(player) => self.players.insert(key.to_vec(), player),
            None => self.players.remove(key),
        };
    }

    pub fn apply(&mut self, item: &SessionItem) -> Result<Update, Error> {
        match item {
            SessionItem::Reopening => {
                self.disconnect();
                Ok(Update::Reopening)
            }
            SessionItem::Rejected { reason } => Ok(Update::Rejected(reason.clone())),
            SessionItem::Reset {
                tick,
                state,
                at_micros,
            } => {
                let mut next = Self::new();
                for entry in state {
                    next.write(&entry.key, Some(&entry.value));
                }
                next.tick = Some(*tick);
                next.clock.reset(*tick, *at_micros);
                *self = next;
                Ok(Update::Reset)
            }
            SessionItem::Tick {
                tick,
                writes,
                at_micros,
                ..
            } => {
                self.clock.received(*tick, *at_micros)?;
                for write in writes {
                    self.write(&write.key, write.value.as_deref());
                }
                self.tick = Some(*tick);
                Ok(Update::Tick)
            }
        }
    }
}
