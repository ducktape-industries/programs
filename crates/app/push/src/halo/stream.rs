//! What each change of the notices record owes the device of the account it is to, and at which class
//! the relay asks for it.
use std::collections::{BTreeMap, BTreeSet};

use notifications_contract::{Actor, Change, Kind, Strength};
use program::{Error, wrong_state};
use push_contract::Class;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Due {
    Notice,
    Ring { by: Actor },
    Over { added: u64, rang: bool },
}

impl Due {
    pub fn class(&self) -> Class {
        match self {
            Due::Notice => Class::Alert,
            Due::Ring { .. } => Class::Ring,
            Due::Over { rang: true, .. } => Class::RingOver,
            Due::Over { rang: false, .. } => Class::Withdraw,
        }
    }
}

/// A change as the record keeps it: its strength where it is a notice, and where it takes one back
/// the change that added it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Noted {
    pub change: Change,
    pub strength: Option<Strength>,
    pub ends: Option<u64>,
}

impl Noted {
    pub fn due(&self) -> Option<Due> {
        let rang = match self.strength? {
            Strength::Ring => true,
            Strength::Alert => false,
            Strength::Present | Strength::Quiet => return None,
        };
        match self.change.kind {
            Kind::Added | Kind::TransferredIn { .. } if rang => Some(Due::Ring {
                by: self.change.actor.clone(),
            }),
            Kind::Added | Kind::TransferredIn { .. } => Some(Due::Notice),
            Kind::Withdrawn | Kind::TransferredOut { .. } => {
                self.ends.map(|added| Due::Over { added, rang })
            }
        }
    }
}

/// Of what is `due` a device that was handed everything through `handed`: neither a notice that is
/// over before it left, nor the end of one the device was never handed.
pub fn owed(due: Vec<(u64, Due)>, handed: u64) -> Vec<(u64, Due)> {
    let over: BTreeSet<u64> = (due.iter())
        .filter_map(|(_, due)| match due {
            Due::Over { added, .. } => Some(*added),
            Due::Notice | Due::Ring { .. } => None,
        })
        .collect();
    (due.into_iter())
        .filter(|(seq, due)| match due {
            Due::Over { added, .. } => *added <= handed,
            Due::Notice | Due::Ring { .. } => !over.contains(seq),
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub through: u64,
    pub recipients: BTreeMap<u64, Vec<(u64, Due)>>,
}

impl Page {
    pub fn after(
        after: u64,
        noted: impl IntoIterator<Item = (Noted, Option<u64>)>,
    ) -> Result<Self, Error> {
        let mut page = Self {
            through: after,
            recipients: BTreeMap::new(),
        };
        for (noted, received) in noted {
            let change = &noted.change;
            if change.seq != page.through + 1 {
                return Err(wrong_state("the notices did not answer in sequence"));
            }
            page.through = change.seq;
            let Some(due) = noted.due() else {
                continue;
            };
            let shown_already = received.is_some_and(|through| change.seq <= through);
            if due == Due::Notice && shown_already {
                continue;
            }
            (page.recipients.entry(change.recipient).or_default()).push((change.seq, due));
        }
        if page.through == after {
            return Err(wrong_state("the notices end before the followed position"));
        }
        Ok(page)
    }
}

#[cfg(test)]
mod tests;
