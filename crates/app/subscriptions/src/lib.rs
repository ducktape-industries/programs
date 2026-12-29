//! The `subscriptions` program: a program subscribes to a duck:// address and is handed, one
//! frame each in the announcer's block, every activity the address's own program announces there,
//! below it or related to it, so a subscriber's refusal never fails the announcer (`rules.rs`).
mod asks;
mod by_trait;
mod figures;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Subscriptions;
pub use subscriptions_contract::*;

sentence::sentences!();

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seeded {
    pub address: String,
    pub subscriber: ProgramId,
    pub deliver: Vec<u8>,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let text = |words: &str| Value::Text(words.to_owned());
    let said = |announced: &Announced| {
        vec![
            field("addresses", text(&announced.addresses.join(", "))),
            field("kind", text(&announced.kind)),
            field("text", text(&announced.text)),
        ]
    };
    match op {
        Op::Subscribe { address, .. } => describe::Description {
            title: "Subscribe".into(),
            fields: vec![field("address", text(address))],
        },
        Op::SubscribeToPublic { address, .. } => describe::Description {
            title: "Subscribe to what anyone may read".into(),
            fields: vec![field("address", text(address))],
        },
        Op::Unsubscribe { address } => describe::Description {
            title: "Unsubscribe".into(),
            fields: vec![field("address", text(address))],
        },
        Op::Announce(announced) => describe::Description {
            title: "Announce".into(),
            fields: said(announced),
        },
        Op::AnnounceTo { announced, readers } => {
            let readers: Vec<String> = readers.iter().map(u64::to_string).collect();
            let mut fields = said(announced);
            fields.push(field("readers", text(&readers.join(", "))));
            describe::Description {
                title: "Announce to some".into(),
                fields,
            }
        }
    }
}
