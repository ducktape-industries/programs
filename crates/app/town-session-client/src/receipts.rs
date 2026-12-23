//! Bounded transient correlation of local requests with exact host receipts.
//! Queued != executed. A Tick may arrive before its send callback; record only
//! observations that could belong to an outstanding unknown receipt. No body
//! matching heuristic, account-wide FIFO, sequence allocation or transport here.
use crate::{Executed, Outcome};
use std::collections::BTreeMap;
use town_contract::{Intent, wire};
use view_wire::methods::{Queued, SessionEvent, SessionInput};

pub const MAX_PENDING: usize = 128;
pub const MAX_EARLY: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Token(u64);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Receipt {
    pub key: Vec<u8>,
    pub seq: u64,
}
impl From<Queued> for Receipt {
    fn from(q: Queued) -> Self {
        Self {
            key: q.key,
            seq: q.seq,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub token: Token,
    pub intent: Intent,
    pub at_micros: u64,
    pub receipt: Option<Receipt>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub request: Pending,
    pub tick: u64,
    pub outcome: Outcome,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    body: Vec<u8>,
    tick: u64,
    outcome: Outcome,
    through: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidAccount,
    InvalidIntent(wire::Error),
    TooManyPending,
    TooManyEarly,
    Exhausted,
    EmptyKey,
    ReceiptChanged,
    DuplicateReceipt,
    BodyMismatch,
    BadOutcomes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipts {
    account: u64,
    last_token: u64,
    pending: BTreeMap<Token, Pending>,
    early: BTreeMap<Receipt, Observation>,
}
impl Receipts {
    pub fn new(account: u64) -> Result<Self, Error> {
        if account == 0 {
            return Err(Error::InvalidAccount);
        }
        Ok(Self {
            account,
            last_token: 0,
            pending: BTreeMap::new(),
            early: BTreeMap::new(),
        })
    }
    pub fn pending(&self) -> impl Iterator<Item = &Pending> {
        self.pending.values()
    }
    /// Tokens NEVER repeat, even after Reset. An old callback cannot bind to
    /// a new prediction. State is not serialized; changing accounts replaces
    /// this tracker and requires a separate watch/controller generation.
    pub fn begin(&mut self, intent: Intent, at_micros: u64) -> Result<Token, Error> {
        wire::encode_intent(intent).map_err(Error::InvalidIntent)?;
        if self.pending.len() >= MAX_PENDING {
            return Err(Error::TooManyPending);
        }
        let id = self.last_token.checked_add(1).ok_or(Error::Exhausted)?;
        let token = Token(id);
        self.pending.insert(
            token,
            Pending {
                token,
                intent,
                at_micros,
                receipt: None,
            },
        );
        self.last_token = id;
        Ok(token)
    }
    /// Invalidates old pending and early observations, not the unique id
    /// counter. Used on Reset, rejection, disconnect or controller teardown.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.early.clear();
    }
    pub fn cancel(&mut self, token: Token) {
        self.pending.remove(&token);
        self.prune();
    }
    fn prune(&mut self) {
        if let Some(first) = self.pending.values().find(|p| p.receipt.is_none()) {
            self.early.retain(|_, o| o.through >= first.token.0);
        } else {
            self.early.clear();
        }
    }
    fn resolve(
        &mut self,
        token: Token,
        receipt: Receipt,
        observation: Observation,
    ) -> Result<Resolved, Error> {
        let p = self.pending.get(&token).expect("caller found token");
        if wire::encode_intent(p.intent).map_err(Error::InvalidIntent)? != observation.body {
            return Err(Error::BodyMismatch);
        }
        let mut request = self.pending.remove(&token).expect("checked token");
        request.receipt = Some(receipt);
        Ok(Resolved {
            request,
            tick: observation.tick,
            outcome: observation.outcome,
        })
    }
    /// Atomic on Err. None means queued but still awaiting Tick, or an old
    /// callback after clear/cancel; neither is execution acknowledgement.
    pub fn queued(&mut self, token: Token, q: Queued) -> Result<Option<Resolved>, Error> {
        if !self.pending.contains_key(&token) {
            return Ok(None);
        }
        let mut next = self.clone();
        let receipt = Receipt::from(q);
        if receipt.key.is_empty() {
            return Err(Error::EmptyKey);
        }
        if next
            .pending
            .values()
            .any(|p| p.token != token && p.receipt.as_ref() == Some(&receipt))
        {
            return Err(Error::DuplicateReceipt);
        }
        let p = next.pending.get_mut(&token).expect("checked token");
        if p.receipt.as_ref().is_some_and(|r| r != &receipt) {
            return Err(Error::ReceiptChanged);
        }
        p.receipt = Some(receipt.clone());
        let resolved = match next.early.remove(&receipt) {
            Some(observation) if observation.through >= token.0 => {
                Some(next.resolve(token, receipt, observation)?)
            }
            _ => None,
        };
        next.prune();
        *self = next;
        Ok(resolved)
    }
    /// Consume only the outcomes returned by a successfully applied Mirror
    /// Tick. Checks mapping before use. Errors are atomic; caller pauses and
    /// discards prediction, rather than dropping acknowledgements silently.
    pub fn observed(
        &mut self,
        tick: u64,
        inputs: &[SessionInput],
        outcomes: &[Executed],
    ) -> Result<Vec<Resolved>, Error> {
        if inputs.len() != outcomes.len() || outcomes.iter().enumerate().any(|(i, o)| i != o.index)
        {
            return Err(Error::BadOutcomes);
        }
        let mut next = self.clone();
        let mut resolved = Vec::new();
        let mut observed: BTreeMap<Receipt, Observation> = BTreeMap::new();
        for (input, outcome) in inputs.iter().zip(outcomes) {
            if input.account != next.account {
                continue;
            }
            let SessionEvent::Sent { seq, key, body } = &input.event else {
                continue;
            };
            let receipt = Receipt {
                key: key.clone(),
                seq: *seq,
            };
            let observation = Observation {
                body: body.clone(),
                tick,
                outcome: outcome.outcome,
                through: next.last_token,
            };
            // First SUCCESS wins. A refused pre-join call can be retried after
            // Joined in the same tick; a duplicate after success is only STALE.
            match observed.get(&receipt) {
                Some(old) if old.outcome == Outcome::Landed => {}
                Some(_) if observation.outcome != Outcome::Landed => {}
                _ => {
                    observed.insert(receipt, observation);
                }
            }
        }
        for (receipt, observation) in observed {
            let known = next
                .pending
                .values()
                .find(|p| p.receipt.as_ref() == Some(&receipt))
                .map(|p| p.token);
            if let Some(token) = known {
                resolved.push(next.resolve(token, receipt.clone(), observation)?);
                next.early.remove(&receipt);
            } else if next.pending.values().any(|p| p.receipt.is_none()) {
                if let Some(old) = next.early.get(&receipt) {
                    if old.outcome != Outcome::Landed {
                        next.early.insert(receipt, observation);
                    }
                } else {
                    if next.early.len() >= MAX_EARLY {
                        return Err(Error::TooManyEarly);
                    }
                    next.early.insert(receipt, observation);
                }
            }
        }
        next.prune();
        *self = next;
        Ok(resolved)
    }
}
