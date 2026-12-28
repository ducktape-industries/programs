//! The `secrets` program: the refs of secrets, the policies each names, where each value is held,
//! and the asks a person's device makes for one, which one judge rules. No value lands here in
//! the clear; the vault, this program's halo code, keeps them (README.md).
mod asks;
mod chosen;
mod ends;
mod following;
pub mod lane;
mod noticed;
mod program;
mod readers;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;
mod vault;
#[cfg(test)]
mod vault_tests;

use crate::state::{ASKS, DELETING, HELD_BY, STORED_FOR};
pub use program::Secrets;
pub use secrets_contract::*;

/// A secret's address after the program: a name with a `/` in it takes a segment for each part.
pub(crate) fn secret_tail(owner: AccountNumber, name: &str) -> Vec<String> {
    let owned = ["secret".to_owned(), owner.to_string()];
    let parts = name.split('/').map(str::to_owned);
    owned.into_iter().chain(parts).collect()
}

pub(crate) fn secret_path(owner: AccountNumber, name: &str) -> Option<String> {
    let tail = secret_tail(owner, name);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(PROGRAM, &tail)
}

pub fn asks_of(key: &[u8]) -> Vec<u8> {
    ASKS.key(&key.to_vec())
}

pub fn ask_written(raw: &[u8]) -> Option<u64> {
    let written = ASKS.owns(raw).then(|| ASKS.key_of(raw).ok()).flatten();
    written.map(|(_, id)| id)
}

pub fn asks_all() -> Vec<u8> {
    ASKS.prefix().as_bytes().to_vec()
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

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let counted = |values: usize| vec![field("values", Value::count(values as u64))];
    let named = |accounts: &[AccountNumber]| {
        let accounts = accounts.iter().copied().map(Value::Account);
        vec![field("accounts", Value::List(accounts.collect()))]
    };
    let (title, fields) = match op {
        Op::Create { name, label, .. } => (
            format!("Make secret {name}"),
            vec![field("label", Value::text(label.clone()))],
        ),
        Op::SetAccess { name, .. } => (format!("Set who may use secret {name}"), Vec::new()),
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
        Op::Store { name, .. } => (
            format!("Put the value of secret {name} in the vault"),
            Vec::new(),
        ),
        Op::Held { secrets, .. } => (
            "Hold secrets' values".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::Dropped { secrets } => (
            "Lost secrets' values".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::Ask { owner, name, .. } => (format!("Ask for secret {owner}/{name}"), Vec::new()),
        Op::Approve { .. } => (
            "Give the asking device the secret's value".to_owned(),
            Vec::new(),
        ),
        Op::Decline { .. } => (
            "Keep the secret's value from the asking device".to_owned(),
            Vec::new(),
        ),
        Op::Answer { id, .. } => (format!("Answer ask {id}"), Vec::new()),
        Op::Close { id } => (format!("Close ask {id}"), Vec::new()),
        Op::Follow { owner, name } => (
            format!("Tell the next asks for secret {owner}/{name} what became of it"),
            Vec::new(),
        ),
        Op::Register => ("Open the vaults' lane".to_owned(), Vec::new()),
        Op::Unplaced { secrets, .. } => (
            "Lose the values of an unplaced node".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::Lost { node, .. } => (
            "Let go of what a computer that runs no vault any more kept".to_owned(),
            vec![field("computer", Value::text(abi::hex(node)))],
        ),
        Op::CarryOn => (
            "Move secrets' older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::HeldValues { values, .. } => ("Hold values".to_owned(), counted(values.len())),
        Op::LostValues { values } => ("Lost values".to_owned(), counted(values.len())),
        Op::UntakenValues { values } => ("Could not take values".to_owned(), counted(values.len())),
        Op::Unanswerable { id, why } => (
            format!("Could not answer ask {id}"),
            vec![field("why", Value::text(why.clone()))],
        ),
        Op::Deleted { values, .. } => ("Deleted values".to_owned(), counted(values.len())),
    };
    describe::Description { title, fields }
}
