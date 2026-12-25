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
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;
mod vault;
#[cfg(test)]
mod vault_tests;

use crate::state::{ASKS, DELETING, HELD_BY, SECRETS, STORED_FOR};
pub use program::Secrets;
pub use secrets_contract::*;

pub fn row_key(owner: AccountNumber, name: &str) -> Vec<u8> {
    SECRETS.key(&(owner, name.to_owned()))
}

pub fn secret_path(owner: AccountNumber, name: &str) -> Option<String> {
    ducklink::path(PROGRAM, &["secret", &owner.to_string(), name])
}

pub fn secret_of(path: &str) -> Option<(AccountNumber, String)> {
    let ours = ducklink::path(PROGRAM, &[])?;
    let rest = path.strip_prefix(&ours)?.strip_prefix('/')?;
    let tail = ducklink::tail(rest).ok()?;
    let [kind, owner, name] = tail.as_slice() else {
        return None;
    };
    let owner = ducklink::number(owner).filter(|_| kind == "secret")?;
    Some((owner, name.clone()))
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
        Op::Offer { name, accounts } => (
            format!("Offer secret {name}"),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
        Op::Withdraw { name, accounts } => (
            format!("Withdraw offers of secret {name}"),
            vec![field("accounts", Value::count(accounts.len() as u64))],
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
        Op::Approve { id } => (format!("Approve ask {id}"), Vec::new()),
        Op::Decline { id } => (format!("Decline ask {id}"), Vec::new()),
        Op::Answer { id, .. } => (format!("Answer ask {id}"), Vec::new()),
        Op::Close { id } => (format!("Close ask {id}"), Vec::new()),
        Op::Follow { owner, name } => (
            format!("Tell the next asks for secret {owner}/{name} what became of it"),
            Vec::new(),
        ),
        Op::Register => ("Register secrets' notices and lane".to_owned(), Vec::new()),
        Op::Unplaced { secrets, .. } => (
            "Lose the values of an unplaced node".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::CarryOn => (
            "Move secrets' older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::IndexChoices { .. } => (
            "Ask the owners of asks that waited before choices".to_owned(),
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
