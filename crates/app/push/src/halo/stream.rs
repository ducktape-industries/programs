//! What each notice owes the device of the account it is to, and at which class the relay asks for it.
use std::collections::{BTreeMap, BTreeSet};

use notifications_trait::{Carried, Strength, ToCarry};
use notifier_trait::Actor;
use push_contract::Class;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Due {
    Notice,
    Ring { by: Actor },
    Over { added: u64, rang: bool },
}

impl Due {
    pub fn of(told: &Carried) -> Option<Due> {
        let rang = match told.strength {
            Strength::Ring => true,
            Strength::Alert => false,
            Strength::Present | Strength::Quiet => return None,
        };
        Some(match told.ends {
            Some(added) => Due::Over { added, rang },
            None if rang => Due::Ring {
                by: told.actor.clone(),
            },
            None => Due::Notice,
        })
    }

    pub fn class(&self) -> Class {
        match self {
            Due::Notice => Class::Alert,
            Due::Ring { .. } => Class::Ring,
            Due::Over { rang: true, .. } => Class::RingOver,
            Due::Over { rang: false, .. } => Class::Withdraw,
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

/// What each account is owed by a page of notices, by its number.
pub fn recipients(told: ToCarry) -> BTreeMap<u64, Vec<(u64, Due)>> {
    let mut recipients: BTreeMap<u64, Vec<(u64, Due)>> = BTreeMap::new();
    for told in told.items.iter().filter_map(|told| told.read()) {
        let owed = recipients.entry(told.account).or_default();
        owed.extend(Due::of(&told).map(|due| (told.number, due)));
    }
    recipients
}

#[cfg(test)]
mod tests;
