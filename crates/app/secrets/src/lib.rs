//! The `secrets` program: each owner's secrets, the accounts let read each, and the copies of its
//! value, one a reader, sealed on the device that put it. No value lands here in the clear and no
//! node opens a copy (README.md).
mod asks;
mod by_trait;
mod copies;
mod ends;
mod following;
mod keys;
mod noticed;
mod program;
mod readers;
mod rules;
mod standing;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;
mod vault;
mod waiting;

use crate::state::{DELETING, HELD_BY, KEYS, READERS, STORED_FOR};
pub use program::Secrets;
pub use secrets_contract::*;

/// A secret's address after the program: a name with a `/` in it takes a segment for each part.
pub(crate) fn secret_tail(owner: AccountNumber, name: &str) -> Vec<String> {
    let owned = ["secret".to_owned(), owner.to_string()];
    let parts = name.split('/').map(str::to_owned);
    owned.into_iter().chain(parts).collect()
}

/// Where the sealing key an account's copies are sealed to is written.
pub fn keys_all() -> Vec<u8> {
    KEYS.prefix().as_bytes().to_vec()
}

/// Where who may read which secret is written.
pub fn readers_all() -> Vec<u8> {
    READERS.prefix().as_bytes().to_vec()
}

pub fn stored_for_of(node: &[u8]) -> Vec<u8> {
    STORED_FOR.key(&node.to_vec())
}

pub fn held_by_of(node: &[u8]) -> Vec<u8> {
    HELD_BY.key(&node.to_vec())
}

pub fn deleting_of(node: &[u8]) -> Vec<u8> {
    DELETING.key(&node.to_vec())
}

/// The number of a value stored before values had numbers.
pub const UNNUMBERED: u64 = 0;

#[allow(deprecated)]
pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let counted = |what: &str, many: usize| vec![field(what, Value::count(many as u64))];
    let named = |accounts: &[AccountNumber]| {
        let accounts = accounts.iter().copied().map(Value::Account);
        vec![field("accounts", Value::List(accounts.collect()))]
    };
    let (title, fields) = match op {
        Op::Create { name, label, .. } => (
            format!("Make secret {name}"),
            vec![field("label", Value::text(label.clone()))],
        ),
        Op::SetAccess { name, .. } => (format!("Clear the policies of secret {name}"), Vec::new()),
        Op::Relabel { name, label } => (
            format!("Relabel secret {name}"),
            vec![field("label", Value::text(label.clone()))],
        ),
        Op::Remove { name } => (format!("Remove secret {name}"), Vec::new()),
        Op::Offer { name, accounts } => {
            (format!("Let accounts open secret {name}"), named(accounts))
        }
        Op::Withdraw { name, accounts } => (
            format!("Stop accounts opening secret {name}"),
            named(accounts),
        ),
        Op::SetKey { .. } => (
            "Say which key secrets are sealed to for this account".to_owned(),
            Vec::new(),
        ),
        Op::Put { name, copies, .. } => (
            format!("Put a value of secret {name}, sealed to its readers"),
            named(&copies.iter().map(|copy| copy.reader).collect::<Vec<_>>()),
        ),
        Op::Hand {
            owner,
            name,
            copies,
            ..
        } => (
            format!("Seal the value of secret {owner}/{name} to more of its readers"),
            named(&copies.iter().map(|copy| copy.reader).collect::<Vec<_>>()),
        ),
        Op::Follow { owner, name } => (
            format!("Take away the next copies that secret {owner}/{name} has no more"),
            Vec::new(),
        ),
        Op::Announced(_) => (
            "Hear what identity says of an account".to_owned(),
            Vec::new(),
        ),
        Op::TellOwners { account, .. } => (
            "Tell the owners of the secrets an account reads how it stands to them".to_owned(),
            named(&[*account]),
        ),
        Op::Moved {
            owner,
            name,
            copies,
            ..
        } => (
            format!("Move the value of secret {owner}/{name} out of the vault to its readers"),
            named(&copies.iter().map(|copy| copy.reader).collect::<Vec<_>>()),
        ),
        Op::LostValues { values } => ("Lost values".to_owned(), counted("values", values.len())),
        Op::Deleted { values, .. } => {
            ("Deleted values".to_owned(), counted("values", values.len()))
        }
        Op::Lost { node, .. } => (
            "Let go of what a computer that runs no vault any more kept".to_owned(),
            vec![field("computer", Value::text(abi::hex(node)))],
        ),
        Op::CarryOn => (
            "Move secrets' older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Store { .. }
        | Op::Held { .. }
        | Op::HeldValues { .. }
        | Op::Dropped { .. }
        | Op::UntakenValues { .. }
        | Op::Unplaced { .. }
        | Op::Register => (
            "Keep a value in a vault, which no network does any more".to_owned(),
            Vec::new(),
        ),
        Op::Ask { .. }
        | Op::Approve { .. }
        | Op::Decline { .. }
        | Op::Answer { .. }
        | Op::Unanswerable { .. }
        | Op::Close { .. } => (
            "Ask for a secret's value, which nobody does any more".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}

sentence::sentences!();
