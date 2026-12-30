//! Which keys open what programs keep encrypted, and whose devices have them. A program says who opens a
//! thing of its own (`openers`); their devices make the thing's key and hand it to one another (`keys`),
//! and what each of them is still to do is written where it wakes them (`owing`).
mod accounts;
mod answers;
mod currency;
mod hearing;
mod keys;
mod openers;
mod owing;
mod program;
mod state;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use encryption_contract::*;

pub use crate::program::Encryption;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let accounts = |named: &[AccountNumber]| {
        let accounts = named.iter().map(|account| Value::Account(*account));
        Value::List(accounts.collect())
    };
    let copied_to = |copies: &[KeyCopy]| {
        let named: Vec<AccountNumber> = copies.iter().map(|copy| copy.account).collect();
        vec![field("accounts", accounts(&named))]
    };
    let told = |thing: &Resource| format!("{} {} of {}", thing.kind, thing.id, thing.program);
    let (title, fields) = match op {
        Op::Create { kind, id, openers } => (
            format!("Have a key made for {kind} {id}, for those who open it"),
            vec![field("accounts", accounts(openers))],
        ),
        Op::Openers {
            kind,
            id,
            joined,
            left,
        } => (
            format!("Change who opens {kind} {id}"),
            vec![
                field("joined", accounts(joined)),
                field("left", accounts(left)),
            ],
        ),
        Op::NewKey { thing, copies, .. } => (
            format!(
                "Make a new key for {}. Whoever wrote this op knows it and could open what is kept from \
                 then on: an app makes one by itself and asks nobody",
                told(thing)
            ),
            copied_to(copies),
        ),
        Op::Copies { thing, copies, .. } => (
            format!(
                "Bring the key of {} to more of those who open it",
                told(thing)
            ),
            copied_to(copies),
        ),
        Op::CopyFailed { thing, .. } => (
            format!(
                "Say that this account's key of {} does not open",
                told(thing)
            ),
            Vec::new(),
        ),
        Op::Bring { thing, name, .. } => (
            format!(
                "Bring an earlier key of {} to those who open it",
                told(thing)
            ),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::CarryOn => (
            "Start to hear mls, and look again at what an account opens".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
