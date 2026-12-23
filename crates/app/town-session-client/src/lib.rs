//! Town's side of the host-verified session.watch wire: the leader's rows, applied as they come.
//! The host has checked who signed each update and the members check the rules, so this reads the
//! rows it knows and passes over the rest.
pub mod clock;
pub mod controller;
pub mod keys;
pub mod prediction;
pub mod receipts;

use std::collections::BTreeMap;
use town_contract::{Player, Pose, model, replay, wire};
use view_wire::methods::{SessionEvent, SessionInput, SessionItem};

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

/// What the leader did with an input, as the sequence it keeps for the input's key says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Landed,
    Superseded,
    Refused,
}

/// The outcome of the input at this index in a Tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    pub index: usize,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    Reset,
    Reopening,
    Tick { executed: Vec<Executed> },
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    players: BTreeMap<Vec<u8>, Player>,
    watermarks: BTreeMap<Vec<u8>, u64>,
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
            watermarks: BTreeMap::new(),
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

    pub fn watermark(&self, account: u64, key: &[u8]) -> Option<u64> {
        self.watermarks.get(&replay::key(account, key)).copied()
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
        if key.starts_with(wire::PLAYER_PREFIX) {
            let player = value.and_then(|bytes| wire::decode_player(key, bytes).ok());
            put(&mut self.players, key, player);
        } else if key.starts_with(replay::PREFIX) {
            let mark = value.and_then(|bytes| replay::decode(key, bytes).ok());
            put(&mut self.watermarks, key, mark.map(|mark| mark.seq));
        }
    }

    fn mark(&self, input: &SessionInput) -> Option<u64> {
        match &input.event {
            SessionEvent::Sent { key, .. } => self.watermark(input.account, key),
            SessionEvent::Joined | SessionEvent::Left => None,
        }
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
                inputs,
                writes,
                at_micros,
            } => {
                self.clock.received(*tick, *at_micros)?;
                let before: Vec<Option<u64>> =
                    inputs.iter().map(|input| self.mark(input)).collect();
                for write in writes {
                    self.write(&write.key, write.value.as_deref());
                }
                self.tick = Some(*tick);
                let executed = inputs.iter().zip(before).enumerate();
                let executed = executed.map(|(index, (input, before))| Executed {
                    index,
                    outcome: outcome(input, before, self.mark(input)),
                });
                Ok(Update::Tick {
                    executed: executed.collect(),
                })
            }
        }
    }
}

fn put<T>(rows: &mut BTreeMap<Vec<u8>, T>, key: &[u8], row: Option<T>) {
    match row {
        Some(row) => rows.insert(key.to_vec(), row),
        None => rows.remove(key),
    };
}

fn outcome(input: &SessionInput, before: Option<u64>, after: Option<u64>) -> Outcome {
    let SessionEvent::Sent { seq, .. } = &input.event else {
        return Outcome::Landed;
    };
    let seq = Some(*seq);
    if before >= seq {
        return Outcome::Superseded;
    }
    match after >= seq {
        true => Outcome::Landed,
        false => Outcome::Refused,
    }
}
