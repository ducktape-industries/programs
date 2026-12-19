//! The sender's place among the notices, and the class each one wakes a device at.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::{Change, Kind, Strength};
use program::{Error, wrong_state};
use push_contract::Class;

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Cursor {
    pub through: u64,
    pub batches: u64,
}

impl Cursor {
    pub fn start(through: u64) -> Self {
        Self {
            through,
            batches: 0,
        }
    }

    pub fn advanced(self, through: u64, sending: bool) -> Result<Self, Error> {
        let batches = self
            .batches
            .checked_add(u64::from(sending))
            .ok_or_else(|| wrong_state("push batch sequence exhausted"))?;
        Ok(Self { through, batches })
    }
}

pub fn class(kind: &Kind, strength: Option<Strength>) -> Option<Class> {
    let received = matches!(kind, Kind::Added | Kind::TransferredIn { .. });
    match (strength?, received) {
        (Strength::Ring, true) => Some(Class::Ring),
        (Strength::Alert, true) => Some(Class::Alert),
        (Strength::Ring | Strength::Alert, false) => Some(Class::Withdraw),
        (Strength::Present | Strength::Quiet, _) => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub through: u64,
    pub recipients: BTreeMap<u64, Vec<(u64, Class)>>,
}

impl Page {
    pub fn after(
        after: u64,
        noted: impl IntoIterator<Item = (Change, Option<Strength>, Option<u64>)>,
    ) -> Result<Self, Error> {
        let mut page = Self {
            through: after,
            recipients: BTreeMap::new(),
        };
        for (change, strength, received) in noted {
            if change.seq != page.through + 1 {
                return Err(wrong_state("the notices did not answer in sequence"));
            }
            page.through = change.seq;
            if received.is_some_and(|through| change.seq <= through) {
                continue;
            }
            if let Some(class) = class(&change.kind, strength) {
                page.recipients
                    .entry(change.recipient)
                    .or_default()
                    .push((change.seq, class));
            }
        }
        if page.through == after {
            return Err(wrong_state("the notices end before the followed position"));
        }
        Ok(page)
    }
}
