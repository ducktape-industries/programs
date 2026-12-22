//! One watch's transient Town controller. It owns no host task or signature.
//! Returned commands must be carried out by the view exactly once; every error
//! requires dropping that watch so the host can log Left. Generation-scoped
//! callbacks and animation requests remain the view's lifetime responsibility.
use crate::{
    Mirror, Update,
    keys::Keys,
    prediction::{self, TimedIntent},
    receipts::{self, Receipts, Token},
};
use std::collections::BTreeMap;
use town_contract::{Intent, Pose, wire};
use view_wire::methods::{Queued, SessionItem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Mirror(crate::Error),
    Receipts(receipts::Error),
    Prediction(prediction::Error),
    Encode(wire::Error),
    NotReady,
    NotJoined,
    NotActivated,
    Rejected(String),
    Refused(town_contract::replay::Error),
}
impl From<crate::Error> for Error {
    fn from(e: crate::Error) -> Self {
        Self::Mirror(e)
    }
}
impl From<receipts::Error> for Error {
    fn from(e: receipts::Error) -> Self {
        Self::Receipts(e)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Send {
    pub token: Token,
    pub body: Vec<u8>,
}

/// Where one own input was pressed and where it is predicted to land, in session ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    pressed_at_presentation_tick: u64,
    lands_at_leader_tick: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    account: u64,
    mirror: Mirror,
    keys: Keys,
    receipts: Receipts,
    stamps: BTreeMap<Token, Stamp>,
    leader_ticks_ahead_of_presentation: u64,
    activated: bool,
    reassert_when_joined: bool,
}
impl Controller {
    pub fn new(account: u64) -> Result<Self, Error> {
        Ok(Self {
            account,
            mirror: Mirror::new(),
            keys: Keys::default(),
            receipts: Receipts::new(account)?,
            stamps: BTreeMap::new(),
            leader_ticks_ahead_of_presentation: 0,
            activated: false,
            reassert_when_joined: false,
        })
    }
    pub fn mirror(&self) -> &Mirror {
        &self.mirror
    }
    pub fn activated(&self) -> bool {
        self.activated
    }
    pub fn intent(&self) -> Intent {
        self.keys.intent()
    }
    pub fn pending(&self) -> usize {
        self.receipts.pending().count()
    }
    pub fn ready(&self) -> bool {
        self.mirror.tick().is_some()
    }
    fn joined(&self) -> bool {
        self.mirror.player(self.account).is_some_and(|p| p.present)
    }
    fn clear_pending(&mut self) {
        self.receipts.clear();
        self.stamps.clear();
    }
    fn own_tick(&self, presentation_tick: u64) -> u64 {
        presentation_tick.saturating_add(self.leader_ticks_ahead_of_presentation)
    }
    fn landed(&mut self, resolved: &receipts::Resolved) {
        let stamp = self.stamps.remove(&resolved.request.token);
        if let Some(stamp) = stamp.filter(|_| resolved.result.is_ok()) {
            self.leader_ticks_ahead_of_presentation = resolved
                .tick
                .saturating_sub(stamp.pressed_at_presentation_tick);
        }
    }
    fn pending_intents(&self) -> Vec<TimedIntent> {
        self.receipts
            .pending()
            .filter_map(|p| {
                self.stamps.get(&p.token).map(|stamp| TimedIntent {
                    tick: stamp.lands_at_leader_tick,
                    intent: p.intent,
                })
            })
            .collect()
    }
    fn check_prediction(&self) -> Result<(), Error> {
        if let Some(p) = self.mirror.player(self.account) {
            prediction::rebase(p, &self.pending_intents()).map_err(Error::Prediction)?;
        }
        Ok(())
    }
    fn send(&mut self, intent: Intent, at_micros: u64, gesture: bool) -> Result<Send, Error> {
        if !self.ready() {
            return Err(Error::NotReady);
        }
        if !self.joined() {
            return Err(Error::NotJoined);
        }
        if !self.activated && !gesture {
            return Err(Error::NotActivated);
        }
        let presentation_tick = self.mirror.presentation_tick(at_micros)?;
        let latest_pending = self.stamps.values().map(|s| s.lands_at_leader_tick).max();
        let lands_at_leader_tick = self
            .own_tick(presentation_tick)
            .max(latest_pending.unwrap_or(0));
        let token = self.receipts.begin(intent, at_micros)?;
        self.stamps.insert(
            token,
            Stamp {
                pressed_at_presentation_tick: presentation_tick,
                lands_at_leader_tick,
            },
        );
        self.activated = true;
        self.check_prediction()?;
        Ok(Send {
            token,
            body: wire::encode_intent(intent).map_err(Error::Encode)?,
        })
    }
    /// First genuine changed-key gesture activates this watch. Disconnected
    /// presses are discarded, never queued for a future Reset/Joined.
    pub fn press(
        &mut self,
        key: &str,
        repeated: bool,
        at_micros: u64,
    ) -> Result<Option<Send>, Error> {
        if !self.ready() || !self.joined() {
            if self.activated {
                self.keys.press(key, repeated);
            } else {
                self.keys.clear();
            }
            return Ok(None);
        }
        let Some(intent) = self.keys.press(key, repeated) else {
            return Ok(None);
        };
        self.send(intent, at_micros, true).map(Some)
    }
    pub fn release(&mut self, key: &str, at_micros: u64) -> Result<Option<Send>, Error> {
        let intent = self.keys.release(key);
        if !self.ready() || !self.joined() {
            return Ok(None);
        }
        intent.map(|i| self.send(i, at_micros, false)).transpose()
    }
    /// Blur or a shortcut releases even when opposed physical keys made the
    /// vector zero. During Reopening only physical state changes; Reset later
    /// reasserts STOP. Hide uses hidden(); disposal ends the watch (close).
    pub fn release_all(&mut self, at_micros: u64) -> Result<Option<Send>, Error> {
        let changed = self.keys.clear();
        if !self.ready() || !self.joined() || !self.activated {
            return Ok(None);
        }
        changed.map(|i| self.send(i, at_micros, false)).transpose()
    }
    /// host.visible has no timestamp. Synthetic key-ups that precede hiding
    /// already settled timed local prediction. Clear physical intent and
    /// queue zero without inventing a prediction timestamp. Caller invokes
    /// once per visible->hidden transition; keep the watch, cancel frames.
    pub fn hidden(&mut self) -> Result<Option<Send>, Error> {
        self.keys.clear();
        if !self.ready() || !self.joined() || !self.activated {
            return Ok(None);
        }
        let token = self.receipts.begin(Intent::STOP, 0)?;
        // No clock origin is invented. Resolution is event-driven only.
        Ok(Some(Send {
            token,
            body: wire::encode_intent(Intent::STOP).map_err(Error::Encode)?,
        }))
    }
    /// Typed reconnect signal from the host. Preserve
    /// activation and current physical keys, but stop all extrapolation and
    /// discard old speculative requests until a replacement Reset arrives.
    pub fn reopening(&mut self) {
        self.mirror.disconnect();
        self.clear_pending();
        self.reassert_when_joined = self.activated;
    }
    /// Caller drops the host Task as well. Never pretend clearing local intent
    /// sent a remote stop: watch teardown supplies authoritative Left.
    pub fn close(&mut self) {
        self.mirror.disconnect();
        self.clear_pending();
        self.keys.clear();
        self.activated = false;
        self.reassert_when_joined = false;
    }
    /// Apply a verified item; returned Send is a current-state reassertion,
    /// not replay of old transitions. Town conservatively treats diagnostic
    /// Rejected as an error: the view voluntarily closes its own watch and
    /// offers Reconnect, even though the host's stream remains nonterminal.
    /// Failed sends already return their own Err/no Queued; this is not a
    /// stuck-input detector. Never infer reopening by matching reason strings.
    pub fn apply(&mut self, item: &SessionItem) -> Result<Option<Send>, Error> {
        let update = self.mirror.apply(item)?;
        match update {
            Update::Reopening => {
                self.reopening();
                return Ok(None);
            }
            Update::Rejected(reason) => return Err(Error::Rejected(reason)),
            Update::Reset => {
                self.clear_pending();
                self.reassert_when_joined = self.activated;
            }
            Update::Tick { executed } => {
                let SessionItem::Tick { tick, inputs, .. } = item else {
                    unreachable!()
                };
                let resolved = self.receipts.observed(*tick, inputs, &executed)?;
                for resolved in resolved {
                    self.landed(&resolved);
                    self.execution_result(&resolved)?;
                }
                self.supersede();
                if !self.joined() {
                    self.clear_pending();
                    self.reassert_when_joined = self.activated;
                }
            }
        }
        self.check_prediction()?;
        if self.reassert_when_joined && self.joined() {
            let at = match item {
                SessionItem::Reset { at_micros, .. } | SessionItem::Tick { at_micros, .. } => {
                    *at_micros
                }
                _ => unreachable!(),
            };
            let send = self.send(self.keys.intent(), at, false)?;
            self.reassert_when_joined = false;
            return Ok(Some(send));
        }
        Ok(None)
    }
    /// Old callback after Reset is ignored by never-reused tokens. View must
    /// additionally ignore callbacks belonging to a different watch/account.
    pub fn queued(&mut self, token: Token, receipt: Queued) -> Result<(), Error> {
        if let Some(resolved) = self.receipts.queued(token, receipt)? {
            self.landed(&resolved);
            self.execution_result(&resolved)?;
        }
        self.supersede();
        self.check_prediction()
    }
    fn execution_result(&self, resolved: &receipts::Resolved) -> Result<(), Error> {
        // A known higher accepted seq makes this lower input impossible now;
        // it is superseded, NOT claimed executed. Rendering follows authority.
        if resolved.result == Err(town_contract::replay::Error::StaleSequence)
            && resolved.request.receipt.as_ref().is_some_and(|r| {
                self.mirror
                    .watermark(self.account, &r.key)
                    .is_some_and(|seq| seq >= r.seq)
            })
        {
            return Ok(());
        }
        resolved.result.map_err(Error::Refused)
    }
    fn supersede(&mut self) {
        let obsolete: Vec<_> = self
            .receipts
            .pending()
            .filter_map(|p| {
                let r = p.receipt.as_ref()?;
                self.mirror
                    .watermark(self.account, &r.key)
                    .filter(|&seq| seq >= r.seq)
                    .map(|_| p.token)
            })
            .collect();
        for token in obsolete {
            self.receipts.cancel(token);
            self.stamps.remove(&token);
        }
    }
    /// Frozen scene rendering while not-ready belongs to the view; do not
    /// sample/extrapolate disconnected authority through this method.
    pub fn sample(&mut self, at_micros: u64) -> Result<Vec<(u64, Pose)>, Error> {
        let mut poses = self.mirror.sample(at_micros)?;
        let presentation_tick = self.mirror.presentation_tick(at_micros)?;
        let own_tick = self.own_tick(presentation_tick);
        if let Some(authority) = self.mirror.player(self.account).filter(|p| p.present) {
            let pose = prediction::sample(authority, &self.pending_intents(), own_tick)
                .map_err(Error::Prediction)?;
            if let Some((_, local)) = poses.iter_mut().find(|(a, _)| *a == self.account) {
                *local = pose;
            }
        }
        Ok(poses)
    }
}
