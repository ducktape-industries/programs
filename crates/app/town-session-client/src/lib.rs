//! Pure Town consumer of the host-verified session.watch wire.
//!
//! No signatures, identity lookup, transport, root/evidence protocol or input
//! publication lives here. The host owns those. This mirror checks Town's row
//! schema and replays each Tick through the SAME reducer as Program::session,
//! including refused calls, before applying its consolidated writes atomically.
//! This gives exact per-input execution outcomes, not guessed acknowledgements
//! from a final watermark. Reset still trusts the host's verified snapshot.
pub mod clock;
pub mod controller;
pub mod keys;
pub mod prediction;
pub mod receipts;

use abi::session::{Call, Event, Input, Sent};
use std::collections::{BTreeMap, BTreeSet};
use town_contract::{Player, Pose, model, replay, wire};
use view_wire::methods::{SessionEvent, SessionInput, SessionItem, SessionWrite};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Clock(clock::Error),
    DuplicateKey,
    UnknownKey,
    DeletedRow,
    Player(wire::Error),
    Watermark(replay::Error),
    FuturePlayer,
    OrphanWatermark,
    WritesDiffer,
}
impl From<clock::Error> for Error {
    fn from(error: clock::Error) -> Self {
        Self::Clock(error)
    }
}

/// An outcome refers to the input at this index in the verified Tick. An Err
/// means that call wrote nothing; other calls in that same tick still ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    pub index: usize,
    pub result: Result<(), replay::Error>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    Reset,
    Reopening,
    Tick {
        executed: Vec<Executed>,
    },
    /// Nonterminal host diagnostic, not a state update or watch-end signal.
    /// A bad state-track object is dropped; a send failure also returns its own
    /// Err/no Queued. The mirror stays at its last good state. Town's controller
    /// deliberately chooses a voluntary watch close and visible Reconnect; this
    /// is consumer recovery policy, not a claim the host ended its stream.
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Player(Player),
    Watermark(replay::Watermark),
}

fn decode(key: &[u8], bytes: &[u8], tick: u64) -> Result<Row, Error> {
    if key.starts_with(wire::PLAYER_PREFIX) {
        let player = wire::decode_player(key, bytes).map_err(Error::Player)?;
        if player.last_event_tick > tick {
            return Err(Error::FuturePlayer);
        }
        Ok(Row::Player(player))
    } else if key.starts_with(replay::PREFIX) {
        Ok(Row::Watermark(
            replay::decode(key, bytes).map_err(Error::Watermark)?,
        ))
    } else {
        // Includes an unsupported schema version: never silently treat it as
        // an empty map or repair the player at spawn.
        Err(Error::UnknownKey)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    players: BTreeMap<u64, Player>,
    watermarks: BTreeMap<(u64, Vec<u8>), u64>,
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
            rows: BTreeMap::new(),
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
        self.players.get(&account)
    }
    pub fn players(&self) -> impl Iterator<Item = &Player> {
        self.players.values()
    }
    pub fn watermark(&self, account: u64, key: &[u8]) -> Option<u64> {
        self.watermarks.get(&(account, key.to_vec())).copied()
    }
    pub fn entries(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.rows.iter().map(|(k, v)| (k.as_slice(), v.as_slice()))
    }
    /// Mutates only the presentation clock, never authoritative motion rows.
    pub fn sample(&mut self, at_micros: u64) -> Result<Vec<(u64, Pose)>, Error> {
        let tick = self.clock.at(at_micros)?;
        self.players
            .values()
            .filter(|p| p.present)
            .map(|p| {
                model::sample(p, tick)
                    .map(|pose| (p.account, pose))
                    .map_err(|e| Error::Player(wire::Error::Model(e)))
            })
            .collect()
    }
    pub fn presentation_tick(&mut self, at_micros: u64) -> Result<u64, Error> {
        Ok(self.clock.at(at_micros)?)
    }
    /// Disconnect invalidates projection. Old rows may be retained to draw a
    /// frozen scene, but no new Tick/control can resume until a fresh Reset.
    pub fn disconnect(&mut self) {
        self.clock.clear();
        self.tick = None;
    }
    fn insert(&mut self, key: Vec<u8>, value: Vec<u8>, row: Row) {
        match row {
            Row::Player(p) => {
                self.players.insert(p.account, p);
            }
            Row::Watermark(w) => {
                self.watermarks.insert((w.account, w.key), w.seq);
            }
        }
        self.rows.insert(key, value);
    }
    /// Err changes neither state nor clock. The controller must pause on Err;
    /// retaining a valid scene is not permission to keep sending/predicting.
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
                    if next.rows.contains_key(&entry.key) {
                        return Err(Error::DuplicateKey);
                    }
                    let row = decode(&entry.key, &entry.value, *tick)?;
                    next.insert(entry.key.clone(), entry.value.clone(), row);
                }
                if next
                    .watermarks
                    .keys()
                    .any(|(account, _)| !next.players.contains_key(account))
                {
                    return Err(Error::OrphanWatermark);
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
                let mut clock = self.clock;
                clock.received(*tick, *at_micros)?;
                // Validate the entire host delta before any mutation. This
                // version of Town never deletes rows, including on Left.
                let mut seen = BTreeSet::new();
                let mut decoded = Vec::with_capacity(writes.len());
                for SessionWrite { key, value } in writes {
                    if !seen.insert(key) {
                        return Err(Error::DuplicateKey);
                    }
                    let bytes = value.as_deref().ok_or(Error::DeletedRow)?;
                    decoded.push(decode(key, bytes, *tick)?);
                }
                // Overlay avoids cloning every retained historical key per
                // tick. It has the engine's last-write-per-key semantics.
                let mut overlay: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
                let mut executed = Vec::with_capacity(inputs.len());
                for (index, input) in inputs.iter().enumerate() {
                    let call = model_call(*tick, input);
                    let player_key = wire::player_key(input.account);
                    let sequence_key = match &input.event {
                        SessionEvent::Sent { key, .. } => Some(replay::key(input.account, key)),
                        _ => None,
                    };
                    let read = |key: &[u8]| {
                        overlay
                            .get(key)
                            .or_else(|| self.rows.get(key))
                            .map(Vec::as_slice)
                    };
                    let result = replay::reduce(
                        read(&player_key),
                        sequence_key.as_deref().and_then(read),
                        &call,
                    );
                    match result {
                        Ok(changes) => {
                            for (key, value) in changes {
                                // Deletion would be a new Town schema policy,
                                // not a silent behaviour change in this client.
                                overlay.insert(key, value.ok_or(Error::DeletedRow)?);
                            }
                            executed.push(Executed {
                                index,
                                result: Ok(()),
                            });
                        }
                        Err(error) => executed.push(Executed {
                            index,
                            result: Err(error),
                        }),
                    }
                }
                if overlay.len() != writes.len()
                    || writes
                        .iter()
                        .any(|w| overlay.get(&w.key) != w.value.as_ref())
                {
                    return Err(Error::WritesDiffer);
                }
                for (write, row) in writes.iter().zip(decoded) {
                    self.insert(
                        write.key.clone(),
                        write.value.clone().expect("validated above"),
                        row,
                    );
                }
                self.tick = Some(*tick);
                self.clock = clock;
                Ok(Update::Tick { executed })
            }
        }
    }
}

/// Only the Town reducer's input fields are used. It deliberately cannot
/// authenticate scheme/proof (watch doesn't expose them). These empty proof
/// placeholders are NEVER passed to a host, signature verifier or transport.
fn model_call(tick: u64, input: &SessionInput) -> Call {
    let event = match &input.event {
        SessionEvent::Joined => Event::Joined,
        SessionEvent::Left => Event::Left,
        SessionEvent::Sent { seq, key, body } => Event::Sent(Sent {
            seq: *seq,
            key: key.clone(),
            body: body.clone(),
            scheme: abi::Scheme::Ed25519,
            proof: Vec::new(),
        }),
    };
    Call {
        tick,
        input: Input {
            account: input.account,
            event,
        },
    }
}
