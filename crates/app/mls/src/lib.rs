//! The `mls` program: one key for each account, whose secret the account's own devices share as an MLS
//! group and no computer of the network ever has. Others seal to its public half (README.md).
mod devices;
mod hearing;
mod keys;
mod program;
mod registry;
mod standing;
mod state;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use mls_contract::*;
pub use program::Mls;

const BY_ITSELF: &str = "an app does this by itself and asks nobody";

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Offer { .. } => format!("Offer this device to the others of this account: {BY_ITSELF}"),
        Op::Found { generation: 0, .. } => {
            "Make the key that things are encrypted to for this account. Whoever wrote this op knows it and could open them".to_owned()
        }
        Op::Found { .. } => {
            "Make a new key for this account, with this device alone. Whoever wrote this op knows it and could open what is encrypted from then on, and every other device waits to be let in again".to_owned()
        }
        Op::Commit { key: Carried::Same { .. }, .. } => {
            format!("Let devices of this account share its key: {BY_ITSELF}")
        }
        Op::Commit { key: Carried::Next(_), .. } => {
            "Make a new key for this account, after one of its keys is gone. Whoever wrote this op knows it and could open what is encrypted from then on".to_owned()
        }
        Op::Seal { .. } => format!("Bring this account's devices a key of it: {BY_ITSELF}"),
        Op::SealToWords { .. } => {
            format!("Leave this account's key for its recovery words: {BY_ITSELF}")
        }
        Op::CarryOn => "Start to hear identity".to_owned(),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}
