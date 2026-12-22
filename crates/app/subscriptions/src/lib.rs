//! The `subscriptions` program: a program subscribes to a duck:// address and is handed, one
//! frame each in the announcer's block, every activity the address's own program announces there,
//! below it or related to it, so a subscriber's refusal never fails the announcer (`rules.rs`).
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Subscriptions;
pub use subscriptions_contract::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seeded {
    pub address: String,
    pub subscriber: ProgramId,
    pub deliver: Vec<u8>,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let text = |words: &str| Value::Text(words.to_owned());
    match op {
        Op::Subscribe { address, .. } => describe::Description {
            title: "Subscribe".into(),
            fields: vec![field("address", text(address))],
        },
        Op::Unsubscribe { address } => describe::Description {
            title: "Unsubscribe".into(),
            fields: vec![field("address", text(address))],
        },
        Op::Announce(announced) => describe::Description {
            title: "Announce".into(),
            fields: vec![
                field("addresses", text(&announced.addresses.join(", "))),
                field("kind", text(&announced.kind)),
                field("text", text(&announced.text)),
            ],
        },
    }
}
